//! The same compiled image must work on inputs supplied after translation.
//! Derive the answers by iterating in Rust, independently of the IR transforms.
use super::{Result, Target, analyze, run_native};

#[test]
fn changing_parameters_and_live_inputs() -> Result {
    for (id, name) in ["measure", "update_state", "evaluate"]
        .into_iter()
        .enumerate()
    {
        let n = 173 + id as u32 * 57;
        let m = 29 + id as u32 * 14;
        let b = 113 - id as u32 * 9;
        let shift = 2 + id as u32 * 5;
        let rounds = 283 + id as u32 * 71;
        let start = id as u32 + 3;
        let change = ["z ^= z >> 5", "z = z ^ (z >> 5)", "z ^= z >> 5"][id];
        let source = format!(
            r#"
#include <stdio.h>
#include <stdlib.h>
static unsigned char buffer[{n}];
static unsigned {name}(unsigned x) {{
    if (x <= 1) return x + {b};
    return {name}(x-2) + {m}u * {name}(x-1);
}}
static unsigned observable(unsigned x, volatile unsigned *visits) {{
    for (unsigned j = 0; j < {rounds}; j++) {{
        x = x * {m}u + {b}u;
        ++*visits;
    }}
    return x;
}}
int main(int argc, char **argv) {{
    if (argc != 2) return 1;
    unsigned seed = (unsigned)strtoul(argv[1], nullptr, 10);
    unsigned x = seed, z = seed, i;
    for (i = {start}; i < {rounds}; ++i) x = x * {m}u + {b}u;
    unsigned saved = i;
    for (i = {start}; i < {rounds}; i++) {{
        z ^= z << {shift};
        {change};
        z ^= {b}u;
    }}
    unsigned step = 1 + (seed & 7u);
    for (i = seed % 19u; i < {n}; i += step) buffer[i] = {m};
    unsigned zeros = seed;
    for (i = 0; i < {n}; ++i) zeros += !buffer[i];
    unsigned visits = 0;
    unsigned answer = observable(z, &visits);
    printf("%u %u %u %u %u %u %u %u\n", x, z, saved, i, zeros, {name}(seed % 12u), answer, visits);
    return 0;
}}
"#
        );
        let mut program = analyze(&source).map_err(|e| e.render(name, &source))?;
        for level in [0, 2] {
            if level == 2 {
                program.optimize_size_and_calls();
            }
            let image = Target::NATIVE
                .map(|target| program.executable(target))
                .transpose()
                .map_err(|e| e.message)?;
            for seed in [0u32, 73, 0x8000_003f, u32::MAX] {
                let mut x = seed;
                let mut z = seed;
                for _ in start..rounds {
                    x = x.wrapping_mul(m).wrapping_add(b);
                    z ^= z << shift;
                    z ^= z >> 5;
                    z ^= b;
                }
                let step = (seed & 7) + 1;
                let written = (n - seed % 19).div_ceil(step);
                let zeros = seed.wrapping_add(n - written);
                let (mut p, mut q) = (b, b + 1);
                for _ in 0..seed % 12 {
                    (p, q) = (q, p.wrapping_add(m.wrapping_mul(q)));
                }
                let answer = (0..rounds).fold(z, |v, _| v.wrapping_mul(m).wrapping_add(b));
                let expected = format!("{x} {z} {rounds} {n} {zeros} {p} {answer} {rounds}\n");
                let input = seed.to_string();
                let (status, output) = program
                    .run_with_args(&[name.into(), input.clone()])
                    .map_err(|e| e.message)?;
                assert_eq!(status, 0);
                assert_eq!(output, expected.as_bytes(), "VM {name} -O{level} {seed}");
                if let Some(binary) = &image {
                    let run = run_native(name, binary, &[&input])?;
                    assert!(run.status.success(), "{name} -O{level} {seed} {run:?}");
                    assert_eq!(run.stdout, expected.as_bytes(), "{name} -O{level} {seed}");
                }
            }
        }
    }
    Ok(())
}

// Exercise signed and unsigned constant quotients, remainders and
// multiply/shift operands in the same live register set. A single image
// receives inputs on both sides of the signed boundary.
#[test]
fn invariant_divisors_and_shifted_operands() -> Result {
    use std::fmt::Write;
    let divisors: [(u64, i64, u32, i32); 6] = [
        (3, -7, 6, -13),
        (14, 19, 35, 23),
        (127, -128, 1024, -101),
        (
            0x8000_0000_0000_0001,
            0x4000_0000_0000_0001,
            u32::MAX,
            i32::MAX,
        ),
        (u64::MAX - 2, -i64::MAX, 0x8000_0003, -i32::MAX),
        (1_000_000_007, 654_321, 0x4000_0011, -765_431),
    ];
    let mut source = String::from(
        r#"
#include <stdlib.h>
#include <stdio.h>
typedef unsigned long U;
int main(int argc, char **argv) {
    if (argc != 2) return 1;
    U x = strtoul(argv[1], nullptr, 10);
    long y = (long)x;
    unsigned z = (unsigned)x;
    int w = (int)x;
"#,
    );
    for (i, (a, b, c, d)) in divisors.iter().enumerate() {
        let m = 3 + 10 * i;
        let s = 1 + 4 * i;
        writeln!(
            source,
            r#"
    printf("%lu %lu %ld %ld %u %u %d %d %lu %u %u\n",
        x / {a}ul, x % {a}ul, y / ({b}l), y % ({b}l),
        z / {c}u, z % {c}u, w / ({d}), w % ({d}),
        x - (U)(y / ({b}l)) * {m}ul, (z << {s}) ^ z, z - (unsigned)(w >> {s}));
    x = ((x * {m}ul + z) ^ (x >> {s})) + (x % {a}ul);
    z = z * {m}u + (unsigned)x;
    w = (int)z;
    y = (long)x;"#
        )?;
    }
    source.push_str("return 0;}\n");
    let name = "invariant-divisors";
    let mut program = analyze(&source).map_err(|e| e.render(name, &source))?;
    for level in [0, 2] {
        if level == 2 {
            program.optimize_size_and_calls();
        }
        let image = Target::NATIVE
            .map(|t| program.executable(t))
            .transpose()
            .map_err(|e| e.message)?;
        for seed in [
            0u64,
            1,
            0x8000_0000,
            0x8000_0000_0000_0000,
            0x7fff_ffff_ffff_ffff,
            u64::MAX,
        ] {
            let mut x = seed;
            let mut z = x as u32;
            let mut expected = String::new();
            for (i, &(a, b, c, d)) in divisors.iter().enumerate() {
                let y = x as i64;
                let w = z as i32;
                let m = 3 + 10 * i as u64;
                let s = 1 + 4 * i;
                writeln!(
                    expected,
                    "{} {} {} {} {} {} {} {} {} {} {}",
                    x / a,
                    x % a,
                    y / b,
                    y % b,
                    z / c,
                    z % c,
                    w / d,
                    w % d,
                    x.wrapping_sub(((y / b) as u64).wrapping_mul(m)),
                    (z << s) ^ z,
                    z.wrapping_sub((w >> s) as u32)
                )?;
                x = (x.wrapping_mul(m).wrapping_add(z as u64) ^ (x >> s)).wrapping_add(x % a);
                z = z.wrapping_mul(m as u32).wrapping_add(x as u32);
            }
            let arg = seed.to_string();
            let (code, out) = program
                .run_with_args(&[name.into(), arg.clone()])
                .map_err(|e| e.message)?;
            assert_eq!(code, 0);
            assert_eq!(out, expected.as_bytes(), "VM -O{level} {seed}");
            if let Some(binary) = &image {
                let run = run_native(name, binary, &[&arg])?;
                assert!(run.status.success(), "-O{level} {seed} {run:?}");
                assert_eq!(run.stdout, expected.as_bytes(), "-O{level} {seed}");
            }
        }
    }
    Ok(())
}

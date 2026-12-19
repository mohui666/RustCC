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

// Keep more live values than either backend has callee-saved registers.
// Exercise direct and indirect calls, including a path that calls neither.
#[test]
fn live_values_and_variable_shifts() -> Result {
    use std::fmt::Write as _;
    let name = "live-values";
    let mut source = String::from(
        r#"
#include <stdlib.h>
#include <stdio.h>
static volatile unsigned long ticks;
static unsigned long step(unsigned long x){ticks++;return x*7+5;}
static unsigned long alter(unsigned long x){ticks++;return x^(x>>17);}
static unsigned long run(unsigned long x,unsigned long (*fn)(unsigned long)){
"#,
    );
    let width = 20;
    for i in 0..width {
        writeln!(source, "unsigned long a{i}=x*{}ul+{}ul;", 2 * i + 1, i * 13)?;
    }
    source.push_str("for(unsigned i=0;i<64;i++){ unsigned n=(i+(unsigned)x)&63;\n");
    for i in 0..width {
        writeln!(source, "a{i}=(a{i} ^ (x << n))+{}ul;", i * 7 + 1)?;
    }
    source.push_str(
        r#"
        if(i%3==1)x=step(x);
        if(i%3==2)x=fn(x);
        x=a0+(a1^(a2-(a3>>(x&63))))+a4;
        x^=a5-(a6+((unsigned)a7<<(n&31)));
        x+=a8^(a9+(a10+((long)a11>>n)));
    "#,
    );
    for i in 0..width {
        writeln!(source, "x=x*3+(a{i}>>n);")?;
    }
    source.push_str(
        r#"}
        return x;
    }
    int main(int argc,char **argv){
        if(argc!=2)return 2;
        unsigned long x=strtoul(argv[1],nullptr,10);
        unsigned long y=run(x,x&1 ? step:alter);
        printf("%lu %lu\n",y,ticks);
        return 0;
    }"#,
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
        for seed in [0u64, 1, 0x7654_3210_1234_5678, u64::MAX] {
            let mut x = seed;
            let mut a = (0..width)
                .map(|i| {
                    x.wrapping_mul((2 * i + 1) as u64)
                        .wrapping_add((i * 13) as u64)
                })
                .collect::<Vec<_>>();
            for i in 0..64u64 {
                let n = i.wrapping_add(x) & 63;
                for (j, v) in a.iter_mut().enumerate() {
                    *v = (*v ^ (x << n)).wrapping_add((j * 7 + 1) as u64);
                }
                if i % 3 == 1 || i % 3 == 2 && seed & 1 != 0 {
                    x = x.wrapping_mul(7).wrapping_add(5);
                } else if i % 3 == 2 {
                    x ^= x >> 17;
                }
                x = a[0]
                    .wrapping_add(a[1] ^ a[2].wrapping_sub(a[3] >> (x & 63)))
                    .wrapping_add(a[4]);
                x ^= a[5].wrapping_sub(a[6].wrapping_add(((a[7] as u32) << (n & 31)) as u64));
                x = x.wrapping_add(
                    a[8] ^ a[9].wrapping_add(a[10].wrapping_add(((a[11] as i64) >> n) as u64)),
                );
                for v in &a {
                    x = x.wrapping_mul(3).wrapping_add(v >> n);
                }
            }
            let expected = format!("{x} 42\n");
            let arg = seed.to_string();
            let (status, output) = program
                .run_with_args(&[name.into(), arg.clone()])
                .map_err(|e| e.message)?;
            assert_eq!(status, 0);
            assert_eq!(output, expected.as_bytes(), "VM -O{level} {seed}");
            if let Some(binary) = &image {
                let run = run_native(name, binary, &[&arg])?;
                assert!(run.status.success(), "-O{level} {seed} {run:?}");
                assert_eq!(run.stdout, expected.as_bytes(), "-O{level} {seed}");
            }
        }
    }
    Ok(())
}

#[test]
fn private_calls_with_external_callbacks() -> Result {
    super::cross_unit_test(
        "callback-div",
        r#"
        typedef long (*Op)(long, int);
        extern long drive(Op, long, int);
        static long part(long a, int d) {
            return a / d + 3*(a % d);
        }
        static long accumulate(long x, long y, int n, int d, Op f) {
            for (int i = 0; i < n; i++) {
                long next = x + (y ^ ((x*5+y) / d + (y*7+x) % d));
                y = x;
                x = f(next, d);
            }
            return x;
        }
        long apply(long x, int d) {
            return accumulate(x, -37, 9, d, part) + drive(part, x, d);
        }
        "#,
        r#"
        long apply(long, int);
        long drive(long (*op)(long, int), long x, int d) {
            return op(x, d);
        }
        int main(void) {
            for (int d=-19; d<=17; d+=4) {
                long x = d*53, y=-37;
                long check = apply(x, d) - x/d - 3*(x%d);
                for(int i=0; i<9; i++) {
                    long q = (x*5+y)/d, r = (y*7+x)%d;
                    long t = x + (y ^ (q+r));
                    y=x;
                    x=t/d + 3*(t%d);
                }
                if(check != x) return 1;
            }
            return 0;
        }
        "#,
    )
}

#[test]
fn tail_calls_across_private_functions() -> Result {
    let Some(target) = Target::NATIVE else {
        return Ok(());
    };
    let name = "tail-calls";
    let source = r#"
        #include <stdio.h>
        #include <stdlib.h>
        typedef unsigned long U;
        static U left(unsigned n, U a, U b, U c, U d);
        static U right(unsigned n, U a, U b, U c, U d) {
            if (!n) return (a+b) ^ (c-d);
            return left(n-1, b+29, c^n, d+a, a*43+b);
        }
        static U left(unsigned n, U a, U b, U c, U d) {
            if (!n) return (a-b) ^ (c+d);
            return right(n-1, d, c+5, b^n, d*27+a);
        }
        static int inspect(int depth, int *outer) {
            if (!depth) return *outer;
            int local=depth*5;
            return inspect(depth-1,&local);
        }
        int main(int argc, char **argv) {
            if(argc!=2 || inspect(8,nullptr)!=5) return 1;
            unsigned n=(unsigned)strtoul(argv[1],nullptr,10);
            U value = n & 1 ? left(n,19,13,7,5) : right(n,19,13,7,5);
            printf("%lu\n",value);
            return 0;
        }
    "#;
    let mut program =
        rustcc::analyze_for_target(source, target).map_err(|e| e.render(name, source))?;
    program.optimize_size_and_calls();
    let whole = program.executable(target).map_err(|e| e.message)?;
    let mut pp = rustcc::Preprocessor::for_target(target).map_err(|e| e.message)?;
    let tokens = pp.process(source, name).map_err(|e| e.message)?;
    let obj = rustcc::relocatable(vec![tokens], target, true, false).map_err(|e| e.message)?;
    let linked = rustcc::link(&[obj], vec![], target, true).map_err(|e| e.message)?;
    for count in [28u64, 1_200_393] {
        let mut left = count % 2 != 0;
        let (mut a, mut b, mut c, mut d) = (19u64, 13u64, 7u64, 5u64);
        for n in (1..=count).rev() {
            (a, b, c, d) = if left {
                (
                    d,
                    c.wrapping_add(5),
                    b ^ n,
                    d.wrapping_mul(27).wrapping_add(a),
                )
            } else {
                (
                    b.wrapping_add(29),
                    c ^ n,
                    d.wrapping_add(a),
                    a.wrapping_mul(43).wrapping_add(b),
                )
            };
            left = !left;
        }
        let answer = if left {
            a.wrapping_sub(b) ^ c.wrapping_add(d)
        } else {
            a.wrapping_add(b) ^ c.wrapping_sub(d)
        };
        let expected = format!("{answer}\n");
        let arg = count.to_string();
        if count < 100 {
            let (status, out) = program
                .run_with_args(&[name.into(), arg.clone()])
                .map_err(|e| e.message)?;
            assert_eq!(status, 0);
            assert_eq!(out, expected.as_bytes());
        }
        for executable in [&whole, &linked] {
            let run = run_native(name, executable, &[&arg])?;
            assert!(run.status.success(), "{count} {run:?}");
            assert_eq!(run.stdout, expected.as_bytes(), "{count}");
        }
    }
    Ok(())
}

// Addresses, lengths, and initial values vary after compilation. Hash the
// entire allocation to catch overwrites on both sides of a partial block.
#[test]
fn vector_prefix_aliases_and_scalar_tails() -> Result {
    let Some(target) = Target::NATIVE else {
        return Ok(());
    };
    let name = "lane-offsets";
    let source = r#"
        #include <stdlib.h>
        #include <stdio.h>
        typedef unsigned U;
        void transform(U*out,U*a,U*b,U k,int start,int n){
            for(int i=start;i<n;++i)
                out[i]=((a[i]+b[i]*k)^(a[i]>>7))+(b[i]&17);
        }
        U sum(U*a,U*b,int start,int n,U h){
            for(int i=start;i<n;++i)h+=a[i]*b[i];
            return h;
        }
        int main(int argc,char **argv){
            if(argc!=2)return 1;
            U h=(U)strtoul(argv[1],nullptr,10),data[224];
            for(int n=0;n<=81;n++){
                for(int offset=-18;offset<=18;offset++){
                    for(int j=0;j<224;j++){
                        h=h*1664525u+1013904223u;
                        data[j]=h^(h>>13);
                    }
                    int first=h%9;
                    U *a=data+24+offset;
                    U *b=data+((n%3)?128:24-offset);
                    transform(data+24,a,b,h,first,n);
                    h=sum(a,b,first,n,h);
                    for(int j=0;j<224;j++)h=(h^data[j])*1000033u;
                }
            }
            printf("%u\n",h);
            return 0;
        }
    "#;
    let mut program =
        rustcc::analyze_for_target(source, target).map_err(|e| e.render(name, source))?;
    program.optimize_size_and_calls();
    let whole = program.executable(target).map_err(|e| e.message)?;
    let mut pp = rustcc::Preprocessor::for_target(target).map_err(|e| e.message)?;
    let tokens = pp.process(source, name).map_err(|e| e.message)?;
    let obj = rustcc::relocatable(vec![tokens], target, true, false).map_err(|e| e.message)?;
    let linked = rustcc::link(&[obj], vec![], target, true).map_err(|e| e.message)?;
    for seed in [0u32, 59047, u32::MAX] {
        let mut h = seed;
        let mut data = [0u32; 224];
        for n in 0..=81 {
            for a in 6..=42 {
                for v in &mut data {
                    h = h.wrapping_mul(1664525).wrapping_add(1013904223);
                    *v = h ^ (h >> 13);
                }
                let first = (h % 9) as usize;
                let b = if n % 3 == 0 { 48 - a } else { 128 };
                for i in first..n {
                    let (x, y) = (data[a + i], data[b + i]);
                    data[24 + i] =
                        (x.wrapping_add(y.wrapping_mul(h)) ^ (x >> 7)).wrapping_add(y & 17);
                }
                for i in first..n {
                    h = h.wrapping_add(data[a + i].wrapping_mul(data[b + i]));
                }
                for &v in &data {
                    h = (h ^ v).wrapping_mul(1000033);
                }
            }
        }
        let arg = seed.to_string();
        for executable in [&whole, &linked] {
            let out = run_native(name, executable, &[&arg])?;
            assert!(out.status.success(), "{seed} {out:?}");
            assert_eq!(out.stdout, format!("{h}\n").as_bytes(), "{seed}");
        }
    }
    Ok(())
}

mod math_tables;
mod pack;
fn main() {
    // Generate the 70 addressable functions from the same operation table
    // used by the type-generic macros. Keep on-demand runtime selection.
    let mut runtime = String::from(include_str!("../src/libc/runtime.c"));
    runtime.push_str(
        include_str!("../src/libc/wide.c")
            .split_once("*/")
            .unwrap()
            .1,
    );
    runtime.push_str(
        include_str!("../src/libc/elementary.c")
            .split_once("*/")
            .unwrap()
            .1,
    );
    let scan = include_str!("../src/libc/scan.c")
        .split_once("*/")
        .unwrap()
        .1;
    let (scanner, functions) = scan.split_at(scan.find("/*@*/").unwrap());
    runtime.push_str(functions);
    for line in include_str!("../src/libc/include/stdbit.h").lines() {
        let Some(def) = line.strip_prefix("#define stdc_") else {
            continue;
        };
        let (name, code) = def.split_once("(x) __rcc_bitop((x),").unwrap();
        let op = code.trim_end_matches(')').parse::<u8>().unwrap();
        for (suffix, ty, width) in [
            ("uc", "unsigned char", 8),
            ("us", "unsigned short", 16),
            ("ui", "unsigned int", 32),
            ("ul", "unsigned long", 64),
            ("ull", "unsigned long long", 64),
        ] {
            let ret = match op {
                10 => "_Bool",
                12 | 13 => ty,
                _ => "unsigned int",
            };
            runtime.push_str(&format!(
                "/*@*/\n{ret} stdc_{name}_{suffix}({ty} x){{return __rcc_bits(x,{width},{op});}}\n"
            ));
        }
    }
    let dest = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    math_tables::build(&dest);
    unicode_tables(&dest);
    wide_tables(&dest);
    std::fs::write(dest.join("powers.bin"), decimal_powers()).unwrap();
    std::fs::write(dest.join("invpi.bin"), two_over_pi()).unwrap();
    let mut cases = String::new();
    for line in include_str!("../tests/standards.tsv")
        .lines()
        .filter(|s| !s.starts_with('#'))
    {
        let mut fields = line.split('\t');
        let (name, clause, expected) = (
            fields.next().unwrap(),
            fields.next().unwrap(),
            fields.next().unwrap(),
        );
        cases.push_str(&format!("{clause}\t{expected}\t{name}\n"));
    }
    std::fs::write(dest.join("features.tsv"), cases).unwrap();
    let mut generic = String::from(
        "#ifndef __RCC_TGMATH\n#define __RCC_TGMATH\n#include <math.h>\n#include <complex.h>\n#define __STDC_VERSION_TGMATH_H__ __STDC_VERSION__\n",
    );
    let complex = include_str!("../src/libc/exports.tsv")
        .lines()
        .find_map(|line| line.strip_prefix("complex\t"))
        .unwrap();
    for name in complex.split_whitespace() {
        let real = matches!(name, "cabs" | "carg" | "cimag" | "creal");
        if matches!(name, "carg" | "cimag" | "conj" | "cproj" | "creal") {
            let control = math_control("x");
            generic.push_str(&format!("#define {name}(x) _Generic(({control}),float:{name}f,float _Complex:{name}f,long double:{name}l,long double _Complex:{name}l,default:{name})(x)\n"));
        }
        for (suffix, ty) in [("f", "float"), ("l", "long double")] {
            let ret = if real {
                ty.to_string()
            } else {
                format!("{ty} _Complex")
            };
            let (extra, arg) = if name == "cpow" {
                (format!(",{ty} _Complex y"), ",y")
            } else {
                (String::new(), "")
            };
            runtime.push_str(&format!(
                "/*@*/\n{ret} {name}{suffix}({ty} _Complex x{extra}){{return {name}(x{arg});}}\n"
            ));
        }
    }
    for (args, names) in [
        (
            "x",
            "acos asin atan cos sin tan acosh asinh atanh cosh sinh tanh exp exp2 exp10 expm1 exp2m1 exp10m1 log log10 log2 log1p logp1 log2p1 log10p1 logb ilogb llogb cbrt fabs sqrt rsqrt ceil floor nearbyint rint lrint llrint round roundeven lround llround trunc sinpi cospi tanpi asinpi acospi atanpi erf erfc lgamma tgamma nextup nextdown",
        ),
        (
            "x,y",
            "atan2 atan2pi hypot pow powr fmod remainder copysign fdim fmax fmin fmaximum fminimum fmaximum_num fminimum_num fmaximum_mag fminimum_mag fmaximum_mag_num fminimum_mag_num nextafter",
        ),
        ("x,i", "ldexp scalbn"),
        ("x,n", "scalbln pown rootn compoundn"),
        ("x,p", "frexp"),
        ("x,y,p", "remquo"),
        ("x,y,z", "fma"),
        ("x,d", "nexttoward"),
        ("x,i,w", "fromfp fromfpx ufromfp ufromfpx"),
    ] {
        for name in names.split_whitespace() {
            let control = math_control(args);
            let cname = if name == "fabs" {
                "cabs".to_string()
            } else {
                format!("c{name}")
            };
            let cases = if complex.split_whitespace().any(|c| c == cname) {
                format!(
                    "float _Complex:{cname}f,double _Complex:{cname},long double _Complex:{cname}l,"
                )
            } else {
                String::new()
            };
            generic.push_str(&format!("#define {name}({args}) __rcc_tgmath _Generic(({control}),{cases}float:{name}f,long double:{name}l,default:{name})({args})\n"));
            for (suffix, ty) in [("f", "float"), ("l", "long double")] {
                if suffix == "f"
                    && matches!(
                        name,
                        "fabs"
                            | "copysign"
                            | "sqrt"
                            | "nextafter"
                            | "nextup"
                            | "nextdown"
                            | "nexttoward"
                            | "fma"
                    )
                {
                    continue;
                }
                let ret = match name {
                    "ilogb" => "int",
                    "llogb" | "lrint" | "lround" => "long",
                    "llrint" | "llround" => "long long",
                    _ => ty,
                };
                let params = args
                    .split(',')
                    .map(|a| {
                        format!(
                            "{} {a}",
                            match a {
                                "i" => "int",
                                "d" => "long double",
                                "w" => "unsigned",
                                "n" if name == "scalbln" => "long",
                                "n" => "long long",
                                "p" => "int *",
                                _ => ty,
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                let call = format!("{name}({args})");
                let result = if ret == "float"
                    && matches!(
                        name,
                        "sin"
                            | "tan"
                            | "asin"
                            | "atan"
                            | "atan2"
                            | "atan2pi"
                            | "atanpi"
                            | "asinpi"
                            | "sinpi"
                            | "tanpi"
                            | "sinh"
                            | "tanh"
                            | "asinh"
                            | "atanh"
                            | "expm1"
                            | "exp2m1"
                            | "exp10m1"
                            | "log1p"
                            | "logp1"
                            | "log2p1"
                            | "log10p1"
                            | "erf"
                    ) {
                    format!("__rcc_inexact_float({call})")
                } else if ret == "float" {
                    format!("__rcc_math_float({call})")
                } else {
                    call
                };
                runtime.push_str(&format!(
                    "/*@*/\n{ret} {name}{suffix}({params}){{return {result};}}\n"
                ));
            }
        }
    }
    for (op, args, body) in [
        ("add", "x,y", "x+y"),
        ("sub", "x,y", "x-y"),
        ("mul", "x,y", "x*y"),
        ("div", "x,y", "x/y"),
        ("sqrt", "x", "sqrt(x)"),
        ("fma", "x,y,z", "fma(x,y,z)"),
    ] {
        let control = math_control(args);
        let params = args
            .split(',')
            .map(|n| format!("long double {n}"))
            .collect::<Vec<_>>()
            .join(",");
        runtime.push_str(&format!(
            "/*@*/\nfloat f{op}l({params}){{return f{op}({args});}}\n/*@*/\ndouble d{op}l({params}){{return {body};}}\n"
        ));
        generic.push_str(&format!(
            "#define f{op}({args}) __rcc_tgmath _Generic(({control}),long double:f{op}l,default:f{op})({args})\n#define d{op}({args}) d{op}l({args})\n"
        ));
    }
    generic.push_str("#endif\n");
    std::fs::write(dest.join("tgmath.h"), generic).unwrap();
    // Resolve lexical runtime dependencies once, outside the compilation
    // hot path. Neither target needs a filesystem or a C compiler for libc.
    // The embedded runtime bypasses preprocessing. Remove full-line
    // comments here without changing slashes inside character or string literals.
    let runtime = runtime
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut chunks = runtime.split("/*@*/");
    let globals = chunks.next().unwrap().split_once("*/").unwrap().1;
    let (globals, threads) = globals.split_once("/* threads.h */").unwrap();
    assert!(
        !["/*", "//", "#"]
            .iter()
            .any(|s| globals.contains(s) || threads.contains(s)),
        "the runtime prelude must contain plain C tokens"
    );
    let mut functions = std::collections::BTreeMap::new();
    for body in chunks {
        if body.trim().is_empty() {
            continue;
        }
        let (decl, _) = body.split_once('{').unwrap();
        let name = decl
            .split_once('(')
            .unwrap()
            .0
            .split_whitespace()
            .last()
            .unwrap()
            .trim_start_matches('*');
        assert!(
            functions.insert(name, (decl, body)).is_none(),
            "duplicate runtime symbol {name}"
        );
    }
    // Literal-only formatters keep the public signature. Resolve each
    // variant's dependencies through the same graph as its full version.
    let variants = [
        ("printf", "__rcc_literal_printf"),
        ("snprintf", "__rcc_real_snprintf"),
        ("__rcc_output", "__rcc_console_output"),
        ("__rcc_finish", "__rcc_console_finish"),
    ]
    .map(|(name, alt)| {
        let (_, body) = functions.remove(alt).unwrap();
        let replacement = body.replacen(alt, name, 1);
        let declaration = functions[name].0;
        assert_eq!(
            replacement.split_once('{').unwrap().0.trim(),
            declaration.trim()
        );
        (
            name,
            replacement[replacement.find('{').unwrap()..].to_owned(),
        )
    });
    let mut exports =
        String::from("pub fn exports(header: &str) -> Option<&'static str> {Some(match header {\n");
    let mut declared = std::collections::BTreeSet::new();
    for row in include_str!("../src/libc/exports.tsv")
        .lines()
        .filter(|s| !s.starts_with('#'))
    {
        let (header, names) = row.split_once('\t').unwrap();
        let mut names: Vec<_> = names.split_whitespace().filter(|&s| s != "-").collect();
        match header {
            "math" | "complex" => {
                let base = names.clone();
                names.extend(functions.keys().copied().filter(|n| {
                    n.strip_suffix(['f', 'l'])
                        .is_some_and(|v| base.contains(&v))
                }));
            }
            "stdbit" => names.extend(
                functions
                    .keys()
                    .copied()
                    .filter(|name| name.starts_with("stdc_")),
            ),
            _ => {}
        }
        declared.extend(names.iter().copied());
        exports.push_str(&format!("{header:?}=>{:?},\n", names.join(" ")));
    }
    exports.push_str("_=>return None,})}\n");
    for &name in functions.keys() {
        assert!(
            name.starts_with("__") || declared.contains(name),
            "no header for {name}"
        );
    }
    let indices: std::collections::BTreeMap<_, _> = functions
        .keys()
        .copied()
        .enumerate()
        .map(|(i, n)| (n, i))
        .collect();
    let mut table = format!(
        "const GLOBALS:&str={globals:?};\nconst SCANNER:&str={scanner:?};\nconst THREAD_GLOBALS:&str={threads:?};\nconst FUNCTIONS:&[RuntimeFunction]=&[\n"
    );
    let dependencies = |body: &str, name: &str| {
        let deps: std::collections::BTreeSet<_> = body
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter(|s| *s != name)
            .filter_map(|s| indices.get(s).copied())
            .collect();
        deps.into_iter().collect::<Vec<_>>()
    };
    // Precompute the transitive callers so a reference from any runtime
    // body also keeps the general formatter, regardless of traversal order.
    let mut callers = vec![Vec::new(); indices.len()];
    let parts = functions
        .values()
        .flat_map(|&(decl, body)| [decl, &body[decl.len()..]])
        .collect::<Vec<_>>();
    let offsets = pack::runtime(&dest, &parts);
    for (name, (_, body)) in functions {
        let deps = dependencies(body, name);
        let i = 2 * indices[name];
        let (decl, body, end) = (offsets[i], offsets[i + 1], offsets[i + 2]);
        for &dep in &deps {
            callers[dep].push(indices[name]);
        }
        table.push_str(&format!(
            "RuntimeFunction{{name:{name:?},decl:{decl},body:{body},end:{end},deps:&{deps:?}}},\n"
        ));
    }
    table.push_str("];");
    // A standalone literal printf can share one fixed stdout buffer. Rule
    // it out transitively for any other stream operation or callback that
    // can interact with this buffer, including paths through the C library.
    let mut effects = std::collections::BTreeSet::new();
    let mut work: Vec<_> = [
        "__rcc_flock",
        "__rcc_finish",
        "__rcc_output",
        "__rcc_attach",
        "__rcc_input",
        "fflush",
        "freopen",
        "fclose",
        "setvbuf",
        "thrd_create",
        "system",
        "signal",
        "abort",
        "atexit",
    ]
    .iter()
    .map(|key| indices[key])
    .collect();
    while let Some(id) = work.pop() {
        if effects.insert(id) {
            work.extend_from_slice(&callers[id]);
        }
    }
    let effects = effects.into_iter().collect::<Vec<_>>();
    table.push_str(&format!("const STREAM_EFFECTS:&[usize]=&{effects:?};\n"));
    for (name, body) in variants {
        if name.starts_with("__rcc_") {
            let id = name.trim_start_matches("__rcc_").to_ascii_uppercase();
            let deps = dependencies(&body, name);
            table.push_str(&format!(
                "const CONSOLE_{id}:(&str,&[usize])=({body:?},&{deps:?});\n"
            ));
            continue;
        }
        if name == "printf" {
            let simple = body
                .replace("__rcc_flock(&__out);", "")
                .replace("__rcc_funlock(&__out);", "");
            assert_ne!(body, simple);
            let used = dependencies(&simple, name);
            table.push_str(&format!(
                "const CONSOLE_PRINTF:(&str,&[usize])=({simple:?},&{used:?});\n"
            ));
        }
        let mut users = std::collections::BTreeSet::new();
        let mut work = callers[indices[name]].clone();
        while let Some(id) = work.pop() {
            if users.insert(id) {
                work.extend_from_slice(&callers[id]);
            }
        }
        let users = users.into_iter().collect::<Vec<_>>();
        let deps = dependencies(&body, name);
        if name == "snprintf" {
            // Only decimal literals reach this entry. Directly reference
            // the decimal converter so that hex digit emission stays dead.
            let decimal = body.replace("__float_text(", "__rcc_decimal_text(");
            assert_ne!(body, decimal);
            let used = dependencies(&decimal, name);
            table.push_str(&format!(
                "const DECIMAL_SNPRINTF:(&str,&[usize])=({decimal:?},&{used:?});\n"
            ));
        }
        let id = name.to_ascii_uppercase();
        table.push_str(&format!(
            "const FAST_{id}:(&str,&[usize])=({body:?},&{deps:?});\nconst {id}_USERS:&[usize]=&{users:?};\n"
        ));
    }
    table.push_str(&exports);
    std::fs::write(dest.join("runtime.rs"), table).unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("none") {
        let dir = env!("CARGO_MANIFEST_DIR");
        println!("cargo:rerun-if-changed=src/guest.ld");
        println!("cargo:rustc-link-arg-bin=rcc=-T{dir}/src/guest.ld");
        println!("cargo:rustc-link-arg-bin=rcc=--build-id=none");
        println!("cargo:rustc-link-arg-bin=rcc=-zmax-page-size=4096");
    }
}

// Only the generic real parameters determine the precision. Each control
// expression is unevaluated, even when a macro argument has side effects.
fn math_control(args: &str) -> String {
    args.split(',')
        .filter(|p| matches!(*p, "x" | "y" | "z"))
        .map(|p| format!("_Generic(({p}),float:0.0f,long double:0.0L,float _Complex:(float _Complex)0,double _Complex:(double _Complex)0,long double _Complex:(long double _Complex)0,default:0.0)"))
        .collect::<Vec<_>>()
        .join("+")
}

// Store the top 64 normalized bits of 10^q. Arithmetic keeps 60 extra
// fraction bits and always truncates downward. After at most 352 steps
// each entry is below the exact significand by fewer than two units.
fn decimal_powers() -> Vec<u8> {
    const ONE: u128 = 1 << 123;
    let mut table = [0u64; 705];
    // Each truncation contributes at most two low units to the final
    // fraction. At 352 steps a 4-bit alignment and two normalized
    // products leave less than 2^16 units of error in the low word.
    let mut low = [0u64; 44];
    table[352] = 1 << 63;
    for dir in [1i32, -1] {
        let mut fraction = ONE;
        let mut exponent = 0;
        for i in 1..=352 {
            if dir > 0 {
                fraction = (fraction * 10) >> 3;
                exponent += 3;
            } else {
                fraction = (fraction << 4) / 10;
                exponent -= 4;
            }
            if fraction >= ONE * 2 {
                fraction >>= 1;
                exponent += 1;
            }
            let q = dir * i;
            assert!((ONE..ONE * 2).contains(&fraction));
            assert_eq!(exponent, (q * 217706) >> 16);
            let index = (352 + q) as usize;
            table[index] = (fraction >> 60) as u64;
            if index < 704 && index.is_multiple_of(16) {
                low[index >> 4] = (fraction << 4) as u64;
            }
        }
    }
    // Split q into a multiple of 16 and a remainder. Reconstruct every
    // entry as the runtime will, and check the extra truncation error.
    let compact: Vec<_> = table[..704]
        .iter()
        .step_by(16)
        .chain(&table[352..368])
        .copied()
        .collect();
    for (i, &original) in table[..704].iter().enumerate() {
        let factor = u128::from(compact[44 + (i & 15)]);
        let p = u128::from(compact[i >> 4]) * factor + ((u128::from(low[i >> 4]) * factor) >> 64);
        let restored = (p >> if p >> 127 == 0 { 63 } else { 64 }) as u64;
        assert!(restored <= original && original - restored <= 4);
    }
    compact
        .into_iter()
        .chain(low)
        .flat_map(u64::to_le_bytes)
        .collect()
}

// One sorted entry per property change. For normalization use two indices
// into the same canonical, non-excluded set of composition pairs.
fn unicode_tables(dest: &std::path::Path) {
    let mut props = vec![0u32; 0x110000];
    let mut pairs = Vec::new();
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
    let input = include_str!("../src/compiler/pp/unicode/Properties.txt");
    for row in input.lines().filter(|s| !s.starts_with('#')) {
        let mut fields = row.split_ascii_whitespace();
        let range = fields.next().unwrap();
        let (a, b) = range.split_once("..").unwrap_or((range, range));
        let value = match fields.next().unwrap() {
            "XID_Start" => 1,
            "XID_Continue" => 2,
            "NFC_N" => 4,
            "NFC_M" => 8,
            "CCC" => u32::from(fields.next().unwrap().parse::<u8>().unwrap()) << 4,
            "Pair" => {
                pairs.push((
                    hex(a),
                    hex(fields.next().unwrap()),
                    hex(fields.next().unwrap()),
                ));
                continue;
            }
            _ => panic!("unknown Unicode field"),
        };
        for p in &mut props[hex(a) as usize..=hex(b) as usize] {
            *p |= value;
        }
    }
    pairs.retain(|&(cp, _, _)| props[cp as usize] & 4 == 0);
    let mut compose: Vec<u16> = (0..u16::try_from(pairs.len()).unwrap()).collect();
    compose.sort_unstable_by_key(|&i| {
        let (_, a, b) = pairs[usize::from(i)];
        (a, b)
    });
    let mut ranges = Vec::new();
    for (cp, &bits) in props.iter().enumerate() {
        if cp == 0 || props[cp - 1] != bits {
            assert!(cp < 1 << 20);
            ranges.push((cp as u32) << 12 | bits);
        }
    }
    let source = format!(
        "static PROPS:&[u32]=&{ranges:?};\nstatic PAIRS:&[(u32,u32,u32)]=&{pairs:?};\nstatic COMPOSE:&[u16]=&{compose:?};\n"
    );
    std::fs::write(dest.join("unicode.rs"), source).unwrap();
}

// Pack each run of equivalent C.UTF-8 characters as a 21-bit starting
// scalar and an 11-bit record index. Store case deltas instead of absolute
// mappings so whole alphabets share a single record.
fn wide_tables(dest: &std::path::Path) {
    const ALPHA: u32 = 1 << 1;
    const BLANK: u32 = 1 << 2;
    const CONTROL: u32 = 1 << 3;
    const GRAPH: u32 = 1 << 5;
    const LOWER: u32 = 1 << 6;
    const PRINT: u32 = 1 << 7;
    const PUNCT: u32 = 1 << 8;
    const SPACE: u32 = 1 << 9;
    const UPPER: u32 = 1 << 10;
    let mut traits = vec![[0u32; 3]; 0x110000];
    let hex = |s: &str| u32::from_str_radix(s, 16).unwrap();
    let input = include_str!("../src/compiler/pp/unicode/Classes.txt");
    for row in input.lines().filter(|s| !s.starts_with('#')) {
        let mut f = row.split_ascii_whitespace();
        let range = f.next().unwrap();
        let (a, b) = range.split_once("..").unwrap_or((range, range));
        let (a, b) = (hex(a), hex(b));
        let mask = match f.next().unwrap() {
            "Alphabetic" => ALPHA,
            "Lowercase" => ALPHA | LOWER,
            "Uppercase" => ALPHA | UPPER,
            "Graphic" => PRINT | GRAPH,
            "Cc" => CONTROL,
            "Zs" => SPACE | BLANK | PRINT,
            "Zl" | "Zp" => SPACE | CONTROL,
            op @ ("ToLower" | "ToUpper") => {
                let index = if op == "ToLower" { 1 } else { 2 };
                traits[a as usize][index] = hex(f.next().unwrap()).wrapping_sub(a);
                continue;
            }
            _ => panic!("invalid character property"),
        };
        for t in &mut traits[a as usize..=b as usize] {
            t[0] |= mask;
        }
    }
    traits[0x85][0] |= SPACE;
    // Basic characters use the narrow classification functions directly.
    traits[..128].fill([0; 3]);
    let mut records = std::collections::BTreeMap::new();
    let mut words = vec![0u32];
    let mut prev = None;
    for (cp, mut row) in traits.into_iter().enumerate() {
        if row[0] & ALPHA != 0 {
            row[0] |= 1;
        } else if row[0] & GRAPH != 0 {
            row[0] |= PUNCT;
        }
        if prev == Some(row) {
            continue;
        }
        prev = Some(row);
        let next = records.len();
        let id = *records.entry(row).or_insert(next);
        assert!(id < 2048);
        words.push(((cp as u32) << 11) | id as u32);
    }
    let base = words.len();
    words[0] = base as u32;
    words.resize(base + records.len() * 3, 0);
    for (row, id) in records {
        let offset = base + 3 * id;
        words[offset..offset + 3].copy_from_slice(&row);
    }
    let bytes: Vec<_> = words.into_iter().flat_map(u32::to_le_bytes).collect();
    std::fs::write(dest.join("wide.bin"), bytes).unwrap();
}

// Machin's identity: pi/2 = 8 atan(1/5) - 2 atan(1/239).
// Fixed point with 96 guard bits, little-endian words. Long division
// yields floor(2^1280 * 2/pi), enough for range reduction even at DBL_MAX.
fn two_over_pi() -> Vec<u8> {
    const N: usize = 44;
    type Number = [u32; N];
    fn divide(a: &mut Number, divisor: u32) {
        let mut r = 0u64;
        for x in a.iter_mut().rev() {
            r = (r << 32) | u64::from(*x);
            *x = (r / u64::from(divisor)) as u32;
            r %= u64::from(divisor);
        }
    }
    fn add(a: &mut Number, b: &Number, subtract: bool) {
        let mut carry = 0i64;
        for (x, y) in a.iter_mut().zip(b) {
            let v = i64::from(*y);
            carry += i64::from(*x) + if subtract { -v } else { v };
            *x = carry as u32;
            carry >>= 32;
        }
        assert_eq!(carry, 0);
    }
    let mut denominator = [0; N];
    for (div, scale, negative) in [(5, 8, false), (239, 2, true)] {
        let mut part = [0; N];
        part[N - 1] = scale;
        divide(&mut part, div);
        for i in 0.. {
            if part == [0; N] {
                break;
            }
            let mut term = part;
            divide(&mut term, 2 * i + 1);
            add(&mut denominator, &term, negative ^ (i % 2 == 1));
            divide(&mut part, div * div);
        }
    }
    let mut r = [0u32; N];
    r[N - 1] = 1;
    let mut out = [0u8; 160];
    for bit in (0..1280).rev() {
        let copy = r;
        add(&mut r, &copy, false);
        if r.iter().rev().cmp(denominator.iter().rev()).is_ge() {
            add(&mut r, &denominator, true);
            out[bit / 8] |= 1 << (bit % 8);
        }
    }
    assert_eq!(&out[152..], &0xa2f9836e4e441529u64.to_le_bytes());
    assert_eq!(&out[..8], &0xf0cfbc209af4361du64.to_le_bytes());
    out.to_vec()
}

//! Exercise the translation limits together, in one program, as specified
//! in ISO C 5.2.5.2. Keep the large generated input out of the source tree.
use super::{Result, Target, run_native};
use rustcc::{Preprocessor, build_units};
use std::{fmt::Write, fs, path::Path};

fn program(source: &str, file: &Path) -> Result {
    let mut pp = Preprocessor::new().map_err(|e| e.message)?;
    let path = file.to_str().unwrap();
    let unit = pp
        .process(source, path)
        .map_err(|e| e.render(path, source))?;
    let mut p = build_units(vec![unit], true).map_err(|e| e.render(path, source))?;
    for opt in [false, true] {
        if opt {
            p.optimize_size_and_calls();
        }
        let (status, out) = p.run().map_err(|e| e.message)?;
        assert_eq!((status, out), (0, vec![]));
        if let Some(target) = Target::NATIVE {
            let image = p.executable(target).map_err(|e| e.message)?;
            let run = run_native(file.file_stem().unwrap().to_str().unwrap(), &image, &[])?;
            assert!(run.status.success(), "{run:?}");
        }
    }
    Ok(())
}

#[test]
fn translation_limits() -> Result {
    let root = std::env::temp_dir().join(format!("rustcc-limits-{}", std::process::id()));
    fs::create_dir(&root)?;
    for i in 0..64 {
        let body = if i == 63 {
            "#define DEEP 1\n".into()
        } else {
            format!("#include \"{}.h\"\n", i + 1)
        };
        fs::write(root.join(format!("{i}.h")), body)?;
    }
    let mut s = String::from(
        "#line 60 \"virtual/missing/main.c\"\n#include \"0.h\"\nstatic_assert(__LINE__==61 && DEEP);\n",
    );
    s.push_str(&"#if DEEP\n".repeat(63));
    s.push_str("static_assert(1);\n");
    s.push_str(&"#endif\n".repeat(63));
    let prefix = "M".repeat(62);
    writeln!(
        s,
        "#define {prefix}a 9\n#define {prefix}b 10\nstatic_assert({prefix}a+1=={prefix}b);"
    )?;
    for i in 0..4095 {
        writeln!(s, "#define M{i} {i}")?;
    }
    let ext = "g".repeat(30);
    writeln!(s, "int {ext}a,{ext}b;")?;
    for i in 0..4095 {
        writeln!(s, "int g{i};")?;
    }
    s.push_str("struct Members{\n");
    for i in 0..1023 {
        writeln!(s, "int f{i};")?;
    }
    s.push_str("} record;\nenum Labels {\n");
    for i in 0..1023 {
        writeln!(s, "E{i},")?;
    }
    s.push_str("};\nstruct Nested {");
    s.push_str(&"struct {".repeat(62));
    s.push_str("int last;");
    s.push_str(&"};".repeat(62));
    s.push_str("} nested;\n");
    let seq = |prefix: &str| {
        (0..127)
            .map(|i| format!("{prefix}{i}"))
            .collect::<Vec<_>>()
            .join(",")
    };
    writeln!(
        s,
        "#define PICK({}) (p126-p0)\nint many({}){{return a126-a0;}}",
        seq("p"),
        seq("int a")
    )?;
    writeln!(s, "const char text[]=\"{}\";", "x".repeat(4095))?;
    writeln!(
        s,
        "unsigned char space[32767];\nint {}{}deep{};",
        "(".repeat(63),
        "*".repeat(12),
        ")".repeat(63)
    )?;
    s.push_str("int select(int key){switch(key){\n");
    for i in 0..1023 {
        writeln!(s, "case E{i}:return {i};")?;
    }
    s.push_str("}return -1;}\nint main(){\n");
    let local = "v".repeat(62);
    writeln!(s, "int {local}a=42,{local}b=41;")?;
    for i in 0..511 {
        writeln!(s, "int v{i};")?;
    }
    writeln!(s, "v510=M4094;\n{}", "{".repeat(126))?;
    writeln!(
        s,
        "if({}v510!=4094{})return 1;",
        "(".repeat(63),
        ")".repeat(63)
    )?;
    writeln!(
        s,
        "if(many({})!=126||PICK({})!=126)return 2;",
        seq(""),
        seq("")
    )?;
    writeln!(
        s,
        "{ext}a={local}a;{ext}b={local}b;if({ext}a-{ext}b!=1)return 3;"
    )?;
    s.push_str("g4094=E1022;record.f1022=g4094;nested.last=select(record.f1022);\n");
    s.push_str("if(nested.last!=1022||select(E511)!=511||select(-1)!=-1)return 4;\n");
    s.push_str(
        "space[32766]=text[4094];if(space[32766]!='x'||sizeof(text)!=4096||deep)return 5;\n",
    );
    s.push_str(&"}".repeat(126));
    s.push_str("return 0;}\n");
    let result = program(&s, &root.join("main.c"));
    fs::remove_dir_all(root)?;
    result
}

#[test]
fn recursive_includes() -> Result {
    let root = std::env::temp_dir().join(format!("rustcc-include-{}", std::process::id()));
    fs::create_dir(&root)?;
    let path = root.join("input.c");
    fs::write(
        root.join("guard.h"),
        "#ifndef GUARD\n#define GUARD 1\n#include \"guard.h\"\n#endif\n",
    )?;
    program("#include \"guard.h\"\nint main(){return GUARD!=1;}", &path)?;
    fs::write(
        root.join("loop.h"),
        "#define STEP 1\n#undef STEP\n#include \"./loop.h\"\n",
    )?;
    let mut pp = Preprocessor::new().map_err(|e| e.message)?;
    let err = pp
        .process("#include \"loop.h\"", path.to_str().unwrap())
        .unwrap_err();
    assert!(err.message.contains("recursive include"));
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn generated_nesting() -> Result {
    let n = 512;
    let mut s = String::from("#define ID(a) a\n");
    for i in 0..n {
        writeln!(s, "#define V{i} V{}", i + 1)?;
    }
    writeln!(s, "#define V{n} 42")?;
    writeln!(
        s,
        "#if {}{}1{} && {}1",
        "(".repeat(n),
        "!".repeat(n),
        ")".repeat(n),
        "0?1/0:".repeat(n)
    )?;
    writeln!(
        s,
        "int {}x{};\nint main(){{{}x={}V0{};return x!=42;}}\n#endif",
        "(".repeat(n),
        ")".repeat(n),
        "if(1)".repeat(n),
        "ID(".repeat(n),
        ")".repeat(n)
    )?;
    program(&s, Path::new("generated.c"))
}

#[test]
fn diagnostics_follow_includes_and_line_control() -> Result {
    let dir = std::env::temp_dir().join(format!("rustcc-source-map-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let compiler =
        std::env::var_os("RUSTCC_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_rcc").into());
    let run = |header: &str, unit: &str| -> Result<String> {
        fs::write(dir.join("first.c"), "int other(void){return 0;}\n")?;
        fs::write(dir.join("second.c"), unit)?;
        fs::write(dir.join("outer.h"), "#include \"inner.h\"\n")?;
        fs::write(dir.join("inner.h"), header)?;
        let out = std::process::Command::new(&compiler)
            .current_dir(&dir)
            .args(["-fsyntax-only", "first.c", "second.c"])
            .output()?;
        assert!(!out.status.success(), "{out:?}");
        Ok(String::from_utf8(out.stderr)?.replace("\r\n", "\n"))
    };
    let unit = "#include \"outer.h\"\nint main(){return 0;}\n";
    let d = run("int f(){\r    return bad;\r}\r", unit)?;
    assert!(
        d.contains("inner.h:2:12: error: undeclared variable 'bad'\n    return bad;\n           ^"),
        "{d}"
    );
    let d = run(
        "#line 7'1 \"virt\\165al.h\"\r\n#warning mark\r\n#line 110\r\nint f(){return missing;}\r\n",
        unit,
    )?;
    assert!(
        d.contains("virtual.h:71:1: warning: mark") && d.contains("virtual.h:110:16: error:"),
        "{d}"
    );
    let d = run(
        "#line 105 \"other.c\"\n\\\n\\\nint f(){return missing;}\n",
        unit,
    )?;
    assert!(d.contains("other.c:107:16: error:"), "{d}");
    let d = run("int ok;\n/* missing close", unit)?;
    assert!(
        d.contains("inner.h:2:1: error: unterminated comment"),
        "{d}"
    );
    let d = run(
        "#line 9 \"rewritten.h\"\nint ok;\n",
        "#line 27 \"main.c\"\n#include \"outer.h\"\nint main(){int 名=0;return bad;}\n",
    )?;
    assert!(d.contains("main.c:28:27: error:"), "{d}");
    let d = run("", "\u{feff}int main(){return \\\r\nunknown;}\r\n")?;
    assert!(d.contains("second.c:2:1: error:"), "{d}");
    let d = run("", "\u{feff}int main(){return unknown;}\n")?;
    assert!(d.contains("second.c:1:19: error:"), "{d}");
    fs::remove_dir_all(dir)?;
    Ok(())
}

use crate::{
    Result, error,
    ir::{
        Function, Module,
        Op::{self, *},
        Ty::{self, *},
        When,
    },
    lex::{self, Token},
};
use alloc::{format, vec::Vec};

#[derive(Clone, Copy)]
enum Expr {
    Place(Ty),
    Value(Ty),
}
#[derive(Clone, Copy)]
struct LocalVar<'s> {
    name: &'s str,
    offset: usize,
    kind: Expr,
}
#[derive(Default)]
struct Parser<'a, 's> {
    tokens: &'a [Token<'s>],
    pos: usize,
    ops: Vec<Op<'s>>,
    locals: Vec<LocalVar<'s>>,
    scope: usize,
    frame: usize,
    labels: usize,
    depth: usize,
    loops: Vec<(usize, usize)>,
}

pub fn parse<'s>(tokens: &[Token<'s>]) -> Result<Module<'s>> {
    let mut p = Parser {
        tokens,
        ..Parser::default()
    };
    let mut module = Module::default();
    while !p.at("") {
        p.eat("static");
        p.need("int")?;
        let name = p.name()?;
        p.need("(")?;
        let mut params = Vec::new();
        let mut names = Vec::new();
        if !p.at(")") && !p.eat("void") {
            loop {
                p.need("int")?;
                let mut ty = p.ty();
                let arg = if lex::ident(p.peek().text) {
                    Some(p.name()?)
                } else {
                    None
                };
                if ty == Int && p.eat("[") {
                    p.need("]")?;
                    ty = Ptr;
                }
                names.push(arg);
                params.push(ty);
                if !p.eat(",") {
                    break;
                }
            }
        }
        p.need(")")?;
        if module
            .declarations
            .get(name.text)
            .is_some_and(|v| v != &params)
        {
            return Err(error(name.at, "conflicting function declaration"));
        }
        module.declarations.insert(name.text, params.to_vec());
        if p.eat(";") {
            continue;
        }
        p.locals.clear();
        p.frame = 0;
        p.labels = 0;
        for (arg, &ty) in names.into_iter().zip(&params) {
            p.bind(
                arg.ok_or_else(|| error(name.at, "parameter needs a name"))?,
                Expr::Place(ty),
                8,
            )?;
        }
        p.need("{")?;
        p.block()?;
        p.ops.extend([Const(0), Return]);
        module.funcs.push(Function {
            name,
            params,
            ops: core::mem::take(&mut p.ops),
            frame: p.frame,
            labels: p.labels,
        });
    }
    Ok(module)
}

impl<'s> Parser<'_, 's> {
    fn peek(&self) -> Token<'s> {
        self.tokens[self.pos]
    }
    fn at(&self, s: &str) -> bool {
        self.peek().text == s
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.at(s) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Result<()> {
        if !self.eat(s) {
            return Err(error(self.peek().at, format!("expected '{s}'")));
        }
        Ok(())
    }
    fn name(&mut self) -> Result<Token<'s>> {
        let t = self.peek();
        if !lex::ident(t.text)
            || matches!(
                t.text,
                "auto"
                    | "break"
                    | "case"
                    | "char"
                    | "const"
                    | "continue"
                    | "default"
                    | "do"
                    | "double"
                    | "else"
                    | "enum"
                    | "extern"
                    | "float"
                    | "for"
                    | "goto"
                    | "if"
                    | "int"
                    | "long"
                    | "register"
                    | "return"
                    | "short"
                    | "signed"
                    | "sizeof"
                    | "static"
                    | "struct"
                    | "switch"
                    | "typedef"
                    | "union"
                    | "unsigned"
                    | "void"
                    | "volatile"
                    | "while"
                    | "printf"
                    | "puts"
                    | "putchar"
            )
        {
            return Err(error(t.at, "expected an identifier"));
        }
        self.pos += 1;
        Ok(t)
    }
    fn ty(&mut self) -> Ty {
        if self.eat("*") { Ptr } else { Int }
    }
    fn bind(&mut self, t: Token<'s>, kind: Expr, size: usize) -> Result<usize> {
        if self.locals[self.scope..].iter().any(|v| v.name == t.text) {
            return Err(error(t.at, "duplicate local variable"));
        }
        self.frame += size.next_multiple_of(8);
        if self.frame > 32768 {
            return Err(error(t.at, "stack frame exceeds 32 KiB"));
        }
        self.locals.push(LocalVar {
            name: t.text,
            kind,
            offset: self.frame,
        });
        Ok(self.frame)
    }
    fn label(&mut self) -> usize {
        let id = self.labels;
        self.labels += 1;
        id
    }
    fn declaration(&mut self) -> Result<()> {
        loop {
            let ty = self.ty();
            let name = self.name()?;
            if ty == Int && self.eat("[") {
                let n = lex::integer(self.peek())?;
                if !(1..=8192).contains(&n) {
                    return Err(error(self.peek().at, "invalid array length"));
                }
                self.pos += 1;
                self.need("]")?;
                self.bind(name, Expr::Value(Ptr), 4 * n as usize)?;
            } else {
                let offset = self.bind(name, Expr::Place(ty), 8)?;
                if self.eat("=") {
                    self.ops.push(Addr(offset));
                    self.value(1, ty)?;
                    self.ops.extend([Assign(ty), Drop]);
                }
            }
            if !self.eat(",") {
                break;
            }
        }
        self.need(";")
    }

    fn block(&mut self) -> Result<()> {
        while self.eat("int") {
            self.declaration()?;
        }
        while !self.eat("}") {
            if self.at("") {
                return Err(error(self.peek().at, "unterminated block"));
            }
            self.statement()?;
        }
        Ok(())
    }
    fn enter(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > 48 {
            return Err(error(self.peek().at, "nesting limit exceeded"));
        }
        Ok(())
    }
    fn statement(&mut self) -> Result<()> {
        self.enter()?;
        self.statement_inner()?;
        self.depth -= 1;
        Ok(())
    }
    fn statement_inner(&mut self) -> Result<()> {
        let start = self.peek();
        if self.eat("{") {
            let outer = self.scope;
            self.scope = self.locals.len();
            self.block()?;
            self.locals.truncate(self.scope);
            self.scope = outer;
        } else if self.eat("return") {
            self.value(1, Int)?;
            self.need(";")?;
            self.ops.push(Return);
        } else if self.eat("if") {
            let alt = self.label();
            self.condition()?;
            self.ops.push(Jz(alt));
            self.statement()?;
            if self.eat("else") {
                let end = self.label();
                self.ops.extend([Jump(end), Label(alt)]);
                self.statement()?;
                self.ops.push(Label(end));
            } else {
                self.ops.push(Label(alt));
            }
        } else if self.eat("while") {
            let (head, done) = (self.label(), self.label());
            self.ops.push(Label(head));
            self.condition()?;
            self.ops.push(Jz(done));
            self.loop_body(done, head)?;
            self.ops.extend([Jump(head), Label(done)]);
        } else if self.eat("do") {
            let (body, test, done) = (self.label(), self.label(), self.label());
            self.ops.push(Label(body));
            self.loop_body(done, test)?;
            self.ops.push(Label(test));
            self.need("while")?;
            self.condition()?;
            self.need(";")?;
            self.ops.extend([Jz(done), Jump(body), Label(done)]);
        } else if self.eat("for") {
            let (test, body, step, done) = (self.label(), self.label(), self.label(), self.label());
            self.need("(")?;
            self.discard_until(";")?;
            self.ops.push(Label(test));
            if !self.eat(";") {
                self.value(1, Int)?;
                self.need(";")?;
                self.ops.push(Jz(done));
            }
            self.ops.extend([Jump(body), Label(step)]);
            self.discard_until(")")?;
            self.ops.extend([Jump(test), Label(body)]);
            self.loop_body(done, step)?;
            self.ops.extend([Jump(step), Label(done)]);
        } else if self.eat("break") || self.eat("continue") {
            let &(done, step) = self
                .loops
                .last()
                .ok_or_else(|| error(start.at, "not inside a loop"))?;
            self.ops
                .push(Jump(if start.text == "break" { done } else { step }));
            self.need(";")?;
        } else if self.eat("puts") || self.eat("printf") {
            self.output(start)?;
        } else {
            self.discard_until(";")?;
        }
        Ok(())
    }
    fn discard_until(&mut self, end: &str) -> Result<()> {
        if !self.eat(end) {
            self.expr(1)?;
            self.ops.push(Drop);
            self.need(end)?;
        }
        Ok(())
    }
    fn condition(&mut self) -> Result<()> {
        self.need("(")?;
        self.value(1, Int)?;
        self.need(")")
    }
    fn loop_body(&mut self, done: usize, step: usize) -> Result<()> {
        self.loops.push((done, step));
        self.statement()?;
        self.loops.pop();
        Ok(())
    }
    fn output(&mut self, kind: Token<'s>) -> Result<()> {
        self.need("(")?;
        let mut data = Vec::new();
        if !self.peek().text.starts_with('"') {
            return Err(error(self.peek().at, "expected a string literal"));
        }
        while self.peek().text.starts_with('"') {
            data.extend(lex::decode(self.peek())?);
            self.pos += 1;
        }
        if let Some(end) = data.iter().position(|&c| c == 0) {
            data.truncate(end);
        }
        let mut count = 0;
        if kind.text == "printf" {
            while self.eat(",") {
                self.value(1, Int)?;
                count += 1;
            }
        }
        self.need(")")?;
        self.need(";")?;
        if kind.text == "puts" {
            data.push(b'\n');
            self.ops.push(Text(data));
            return Ok(());
        }
        let mut text = Vec::new();
        let mut bytes = data.into_iter();
        let mut left = count;
        while let Some(c) = bytes.next() {
            if c != b'%' {
                text.push(c);
                continue;
            }
            let spec = bytes.next();
            if spec == Some(b'%') {
                text.push(b'%');
                continue;
            }
            if !text.is_empty() {
                self.ops.push(Text(core::mem::take(&mut text)));
            }
            if left == 0 {
                return Err(error(kind.at, "missing printf argument"));
            }
            left -= 1;
            self.ops.push(match spec {
                Some(b'd' | b'i') => Decimal(left),
                Some(b'c') => Character(left),
                _ => return Err(error(kind.at, "unsupported printf format")),
            });
        }
        if left != 0 {
            return Err(error(kind.at, "extra printf argument"));
        }
        if !text.is_empty() {
            self.ops.push(Text(text));
        }
        for _ in 0..count {
            self.ops.push(Drop);
        }
        Ok(())
    }
    fn load(&mut self, e: Expr) -> Ty {
        match e {
            Expr::Place(t) => {
                self.ops.push(Read(t));
                t
            }
            Expr::Value(t) => t,
        }
    }
    fn require(&mut self, e: Expr, t: Ty) -> Result<()> {
        if self.load(e) != t {
            return Err(error(self.peek().at, "incompatible types"));
        }
        Ok(())
    }
    fn value(&mut self, min: u8, t: Ty) -> Result<()> {
        let e = self.expr(min)?;
        self.require(e, t)
    }
    fn expr(&mut self, min: u8) -> Result<Expr> {
        self.enter()?;
        let mut lhs = self.prefix()?;
        loop {
            let t = self.peek();
            let precedence = match t.text {
                "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" => 1,
                "?" => 2,
                "||" => 3,
                "&&" => 4,
                "|" => 5,
                "^" => 6,
                "&" => 7,
                "==" | "!=" => 8,
                "<" | ">" | "<=" | ">=" => 9,
                "<<" | ">>" => 10,
                "+" | "-" => 11,
                "*" | "/" | "%" => 12,
                _ => break,
            };
            if precedence < min {
                break;
            }
            self.pos += 1;
            if precedence == 1 {
                let Expr::Place(ty) = lhs else {
                    return Err(error(t.at, "assignment requires a modifiable lvalue"));
                };
                if t.text == "=" {
                    self.value(1, ty)?;
                } else {
                    self.ops.extend([Dup, Read(ty)]);
                    self.infix(ty, &t.text[..t.text.len() - 1], 1)?;
                }
                self.ops.push(Assign(ty));
                lhs = Expr::Value(ty);
            } else if precedence == 2 {
                self.require(lhs, Int)?;
                let (alt, end) = (self.label(), self.label());
                self.ops.push(Jz(alt));
                let yes = self.expr(1)?;
                let ty = self.load(yes);
                self.need(":")?;
                self.ops.extend([Jump(end), Label(alt)]);
                self.value(2, ty)?;
                self.ops.push(Label(end));
                lhs = Expr::Value(ty);
            } else if matches!(t.text, "||" | "&&") {
                self.require(lhs, Int)?;
                let (skip, end) = (self.label(), self.label());
                if t.text == "||" {
                    self.ops.push(Unary("!"));
                }
                self.ops.push(Jz(skip));
                self.value(precedence + 1, Int)?;
                self.ops.extend([
                    Unary("!"),
                    Unary("!"),
                    Jump(end),
                    Label(skip),
                    Const(i32::from(t.text == "||")),
                    Label(end),
                ]);
                lhs = Expr::Value(Int);
            } else {
                let ty = self.load(lhs);
                self.infix(ty, t.text, precedence + 1)?;
                lhs = Expr::Value(ty);
            }
        }
        self.depth -= 1;
        Ok(lhs)
    }
    fn infix(&mut self, ty: Ty, op: &'s str, min: u8) -> Result<()> {
        self.value(min, Int)?;
        match ty {
            Int => self.ops.push(Binary(op)),
            Ptr if matches!(op, "+" | "-") => {
                if op == "-" {
                    self.ops.push(Unary("-"));
                }
                self.ops.push(Index);
            }
            _ => return Err(error(self.peek().at, "unsupported pointer operation")),
        }
        Ok(())
    }
    fn update(&mut self, t: Token<'s>, e: Expr, when: When) -> Result<Expr> {
        let Expr::Place(ty) = e else {
            return Err(error(t.at, "expected a modifiable lvalue"));
        };
        let step = if ty == Ptr { 4 } else { 1 };
        self.ops
            .push(Update(ty, if t.text == "++" { step } else { -step }, when));
        Ok(Expr::Value(ty))
    }
    fn prefix(&mut self) -> Result<Expr> {
        let t = self.peek();
        match t.text {
            "!" | "~" | "+" | "-" => {
                self.pos += 1;
                self.value(13, Int)?;
                self.ops.push(Unary(t.text));
                return Ok(Expr::Value(Int));
            }
            "++" | "--" => {
                self.pos += 1;
                let e = self.expr(13)?;
                return self.update(t, e, When::Before);
            }
            "*" => {
                self.pos += 1;
                self.value(13, Ptr)?;
                return Ok(Expr::Place(Int));
            }
            "&" => {
                self.pos += 1;
                if !matches!(self.expr(13)?, Expr::Place(Int)) {
                    return Err(error(t.at, "expected an int lvalue"));
                }
                return Ok(Expr::Value(Ptr));
            }
            _ => {}
        }
        let mut e = self.atom()?;
        loop {
            let t = self.peek();
            if self.eat("[") {
                self.require(e, Ptr)?;
                self.value(1, Int)?;
                self.need("]")?;
                self.ops.push(Index);
                e = Expr::Place(Int);
            } else if self.eat("++") || self.eat("--") {
                e = self.update(t, e, When::After)?;
            } else {
                break;
            }
        }
        Ok(e)
    }
    fn atom(&mut self) -> Result<Expr> {
        let t = self.peek();
        if self.eat("(") {
            let e = self.expr(1)?;
            self.need(")")?;
            return Ok(e);
        }
        if t.text.starts_with('\'') {
            let bytes = lex::decode(t)?;
            if bytes.len() != 1 {
                return Err(error(t.at, "expected one character"));
            }
            self.pos += 1;
            self.ops.push(Const(i32::from(bytes[0])));
        } else if t.text.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            self.pos += 1;
            self.ops.push(Const(lex::integer(t)?));
        } else if self.eat("putchar") {
            self.need("(")?;
            self.value(1, Int)?;
            self.need(")")?;
            self.ops.push(Putchar);
        } else {
            let name = self.name()?;
            let var = self
                .locals
                .iter()
                .rev()
                .find(|v| v.name == name.text)
                .copied();
            if self.eat("(") {
                if var.is_some() {
                    return Err(error(t.at, "local variable is not callable"));
                }
                let mut args = Vec::new();
                if !self.at(")") {
                    loop {
                        let arg = self.expr(1)?;
                        args.push(self.load(arg));
                        if !self.eat(",") {
                            break;
                        }
                    }
                }
                self.need(")")?;
                self.ops.push(Call(name, args, 0));
            } else {
                let var =
                    var.ok_or_else(|| error(t.at, format!("undeclared variable '{}'", t.text)))?;
                self.ops.push(Addr(var.offset));
                return Ok(var.kind);
            }
        }
        Ok(Expr::Value(Int))
    }
}

use std::io::Write;

use crate::{
    chunk::{Chunk, OpCode, UpvalueDesc},
    objects::{Heap, Obj, ObjFunction, ObjId},
    precedence::Precedence,
    scanner::Scanner,
    token::{TokenResult, TokenType},
    value::Value,
};

const MAX_LOCALS: usize = 256;
const MAX_UPVALUES: usize = 256;
const MAX_ARGS: usize = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FunctionType {
    Function,
    Initializer,
    Method,
    Script,
}

#[derive(Debug, Clone)]
struct Local<'a> {
    name: &'a str,
    depth: Option<usize>,
    is_captured: bool,
}

#[derive(Debug)]
struct FunctionCompiler<'a> {
    function: ObjFunction,
    function_type: FunctionType,
    locals: Vec<Local<'a>>,
    upvalues: Vec<UpvalueDesc>,
    scope_depth: usize,
}

impl<'a> FunctionCompiler<'a> {
    fn new(function_type: FunctionType, name: Option<ObjId>) -> Self {
        let slot0_name = match function_type {
            FunctionType::Method | FunctionType::Initializer => "this",
            FunctionType::Function | FunctionType::Script => "",
        };
        let mut locals = Vec::with_capacity(16);
        locals.push(Local {
            name: slot0_name,
            depth: Some(0),
            is_captured: false,
        });

        Self {
            function: ObjFunction::new(name),
            function_type,
            locals,
            upvalues: Vec::new(),
            scope_depth: 0,
        }
    }
}

#[derive(Debug)]
struct ClassCompiler {
    has_superclass: bool,
}

pub struct Compiler<'a, 'h> {
    scanner: Scanner<'a>,
    heap: &'h mut Heap,
    err_out: &'h mut dyn Write,
    previous: TokenResult<'a>,
    current: TokenResult<'a>,
    pub had_error: bool,
    panic_mode: bool,
    compilers: Vec<FunctionCompiler<'a>>,
    class_compilers: Vec<ClassCompiler>,
}

impl<'a, 'h> Compiler<'a, 'h> {
    pub fn compile(
        source: &'a str,
        heap: &'h mut Heap,
        err_out: &'h mut dyn Write,
    ) -> Option<ObjId> {
        let mut compiler = Compiler {
            scanner: Scanner::new(source),
            heap,
            err_out,
            previous: TokenResult::invalid(),
            current: TokenResult::invalid(),
            had_error: false,
            panic_mode: false,
            compilers: vec![FunctionCompiler::new(FunctionType::Script, None)],
            class_compilers: Vec::new(),
        };

        compiler.advance();

        while !compiler.matches(TokenType::Eof) {
            compiler.declaration();
        }

        let (function, _) = compiler.end_compiler();

        if compiler.had_error {
            None
        } else {
            let func_id = compiler.heap.alloc(Obj::Function(function));
            Some(func_id)
        }
    }

    fn current_compiler(&self) -> &FunctionCompiler<'a> {
        self.compilers.last().expect("No active FunctionCompiler")
    }

    fn current_compiler_mut(&mut self) -> &mut FunctionCompiler<'a> {
        self.compilers
            .last_mut()
            .expect("No active FunctionCompiler")
    }

    fn current_chunk(&self) -> &Chunk {
        &self.current_compiler().function.chunk
    }

    fn current_chunk_mut(&mut self) -> &mut Chunk {
        &mut self.current_compiler_mut().function.chunk
    }

    fn advance(&mut self) {
        self.previous = self.current.clone();

        loop {
            self.current = self.scanner.scan_token();
            if self.current.token_type != TokenType::Error {
                break;
            }
            let message = match &self.current.data {
                Err(msg) => msg.clone(),
                Ok(_) => String::new(),
            };
            self.error_at_current(&message);
        }
    }

    fn consume(&mut self, expected_type: TokenType, message: &str) {
        if self.current.token_type == expected_type {
            self.advance();
        } else {
            self.error_at_current(message);
        }
    }

    fn check(&self, token_type: TokenType) -> bool {
        self.current.token_type == token_type
    }

    fn matches(&mut self, expected: TokenType) -> bool {
        if !self.check(expected) {
            return false;
        }
        self.advance();
        true
    }

    fn emit_op(&mut self, op: OpCode) {
        let line = self.previous.line;
        self.current_chunk_mut().write(op, line);
    }

    fn emit_ops(&mut self, op1: OpCode, op2: OpCode) {
        self.emit_op(op1);
        self.emit_op(op2);
    }

    fn emit_return(&mut self) {
        if self.current_compiler().function_type == FunctionType::Initializer {
            self.emit_op(OpCode::GetLocal(0));
        } else {
            self.emit_op(OpCode::Nil);
        }
        self.emit_op(OpCode::Return);
    }

    fn make_constant(&mut self, value: Value) -> usize {
        self.current_chunk_mut().add_constant(value)
    }

    fn emit_constant(&mut self, value: Value) {
        let constant = self.make_constant(value);
        self.emit_op(OpCode::Constant(constant));
    }

    fn emit_jump(&mut self, op: OpCode) -> usize {
        self.emit_op(op);
        self.current_chunk().op_count() - 1
    }

    fn patch_jump(&mut self, offset: usize) {
        let jump = self.current_chunk().op_count() - offset - 1;
        let patched = match self.current_chunk().code[offset] {
            OpCode::Jump(_) => OpCode::Jump(jump),
            OpCode::JumpIfFalse(_) => OpCode::JumpIfFalse(jump),
            ref other => panic!("Attempted to patch non-jump opcode {:?}", other),
        };
        self.current_chunk_mut().op_patch(offset, patched);
    }

    fn emit_loop(&mut self, loop_start: usize) {
        let offset = self.current_chunk().op_count() - loop_start + 1;
        self.emit_op(OpCode::Loop(offset));
    }

    fn end_compiler(&mut self) -> (ObjFunction, Vec<UpvalueDesc>) {
        self.emit_return();
        let finished = self.compilers.pop().expect("Compiler stack underflow");

        #[cfg(feature = "debug_print_code")]
        if !self.had_error {
            let name = match finished.function.name {
                Some(id) => self.heap.as_string(id).to_string(),
                None => "<script>".to_string(),
            };
            finished.function.chunk.disassemble(&name, self.heap);
        }

        (finished.function, finished.upvalues)
    }

    fn begin_scope(&mut self) {
        self.current_compiler_mut().scope_depth += 1;
    }

    fn end_scope(&mut self) {
        self.current_compiler_mut().scope_depth -= 1;
        let depth = self.current_compiler().scope_depth;

        while let Some(local) = self.current_compiler().locals.last() {
            if local.depth.is_some_and(|d| d > depth) {
                let is_captured = local.is_captured;
                self.current_compiler_mut().locals.pop();
                if is_captured {
                    self.emit_op(OpCode::CloseUpvalue);
                } else {
                    self.emit_op(OpCode::Pop);
                }
            } else {
                break;
            }
        }
    }

    fn error_at_current(&mut self, message: &str) {
        self.error_at(true, message);
    }

    fn error(&mut self, message: &str) {
        self.error_at(false, message);
    }

    fn error_at(&mut self, at_current: bool, message: &str) {
        if self.panic_mode {
            return;
        }
        self.panic_mode = true;

        let token = if at_current {
            &self.current
        } else {
            &self.previous
        };

        let _ = write!(self.err_out, "[line {}] Error", token.line);
        match token.token_type {
            TokenType::Eof => {
                let _ = write!(self.err_out, " at end");
            }
            TokenType::Error => {}
            _ => {
                let _ = write!(self.err_out, " at '{}'", token.lexeme());
            }
        }
        let _ = writeln!(self.err_out, ": {}", message);
        self.had_error = true;
    }

    fn synchronize(&mut self) {
        self.panic_mode = false;

        while self.current.token_type != TokenType::Eof {
            if self.previous.token_type == TokenType::Semicolon {
                return;
            }
            match self.current.token_type {
                TokenType::Class
                | TokenType::Fun
                | TokenType::Var
                | TokenType::For
                | TokenType::If
                | TokenType::While
                | TokenType::Print
                | TokenType::Return => return,
                _ => {}
            }
            self.advance();
        }
    }

    // --- Declarations & Statements ---

    fn declaration(&mut self) {
        if self.matches(TokenType::Class) {
            self.class_declaration();
        } else if self.matches(TokenType::Fun) {
            self.fun_declaration();
        } else if self.matches(TokenType::Var) {
            self.var_declaration();
        } else {
            self.statement();
        }

        if self.panic_mode {
            self.synchronize();
        }
    }

    fn class_declaration(&mut self) {
        self.consume(TokenType::Identifier, "Expect class name.");
        let class_name = self.previous.lexeme();
        let name_constant = self.identifier_constant(class_name);
        self.declare_variable();

        self.emit_op(OpCode::Class(name_constant));
        self.define_variable(name_constant);

        self.class_compilers.push(ClassCompiler {
            has_superclass: false,
        });

        if self.matches(TokenType::Less) {
            self.consume(TokenType::Identifier, "Expect superclass name.");
            self.variable(false);

            if class_name == self.previous.lexeme() {
                self.error("A class can't inherit from itself.");
            }

            self.begin_scope();
            self.add_local("super");
            self.define_variable(0);

            self.named_variable(class_name, false);
            self.emit_op(OpCode::Inherit);
            self.class_compilers.last_mut().unwrap().has_superclass = true;
        }

        self.named_variable(class_name, false);
        self.consume(TokenType::LeftBrace, "Expect '{' before class body.");
        while !self.check(TokenType::RightBrace) && !self.check(TokenType::Eof) {
            self.method();
        }
        self.consume(TokenType::RightBrace, "Expect '}' after class body.");
        self.emit_op(OpCode::Pop);

        if self.class_compilers.last().unwrap().has_superclass {
            self.end_scope();
        }

        self.class_compilers.pop();
    }

    fn method(&mut self) {
        self.consume(TokenType::Identifier, "Expect method name.");
        let method_name = self.previous.lexeme();
        let constant = self.identifier_constant(method_name);

        let func_type = if method_name == "init" {
            FunctionType::Initializer
        } else {
            FunctionType::Method
        };
        self.function(func_type);
        self.emit_op(OpCode::Method(constant));
    }

    fn fun_declaration(&mut self) {
        let global = self.parse_variable("Expect function name.");
        self.mark_initialized();
        self.function(FunctionType::Function);
        self.define_variable(global);
    }

    fn function(&mut self, func_type: FunctionType) {
        let name_id = self.heap.intern_string(self.previous.lexeme());
        self.compilers
            .push(FunctionCompiler::new(func_type, Some(name_id)));
        self.begin_scope();

        self.consume(TokenType::LeftParen, "Expect '(' after function name.");
        if !self.check(TokenType::RightParen) {
            loop {
                self.current_compiler_mut().function.arity += 1;
                if self.current_compiler().function.arity > MAX_ARGS {
                    self.error_at_current("Can't have more than 255 parameters.");
                }
                let constant = self.parse_variable("Expect parameter name.");
                self.define_variable(constant);
                if !self.matches(TokenType::Comma) {
                    break;
                }
            }
        }
        self.consume(TokenType::RightParen, "Expect ')' after parameters.");
        self.consume(TokenType::LeftBrace, "Expect '{' before function body.");
        self.block();

        let (function, upvalues) = self.end_compiler();
        let func_id = self.heap.alloc(Obj::Function(function));
        let constant = self.make_constant(Value::Obj(func_id));
        self.emit_op(OpCode::Closure(constant, upvalues.into_boxed_slice()));
    }

    fn var_declaration(&mut self) {
        let global = self.parse_variable("Expect variable name.");

        if self.matches(TokenType::Equal) {
            self.expression();
        } else {
            self.emit_op(OpCode::Nil);
        }
        self.consume(
            TokenType::Semicolon,
            "Expect ';' after variable declaration.",
        );

        self.define_variable(global);
    }

    fn parse_variable(&mut self, error_message: &str) -> usize {
        self.consume(TokenType::Identifier, error_message);
        self.declare_variable();
        if self.current_compiler().scope_depth > 0 {
            return 0;
        }
        self.identifier_constant(self.previous.lexeme())
    }

    fn identifier_constant(&mut self, name: &str) -> usize {
        let str_id = self.heap.intern_string(name);
        self.make_constant(Value::Obj(str_id))
    }

    fn declare_variable(&mut self) {
        if self.current_compiler().scope_depth == 0 {
            return;
        }

        let name = self.previous.lexeme();
        let scope_depth = self.current_compiler().scope_depth;
        let mut duplicate = false;

        for local in self.current_compiler().locals.iter().rev() {
            if let Some(d) = local.depth {
                if d < scope_depth {
                    break;
                }
            }
            if local.name == name {
                duplicate = true;
                break;
            }
        }

        if duplicate {
            self.error("Already a variable with this name in this scope.");
        }

        self.add_local(name);
    }

    fn add_local(&mut self, name: &'a str) {
        if self.current_compiler().locals.len() == MAX_LOCALS {
            self.error("Too many local variables in function.");
            return;
        }
        self.current_compiler_mut().locals.push(Local {
            name,
            depth: None,
            is_captured: false,
        });
    }

    fn define_variable(&mut self, global: usize) {
        if self.current_compiler().scope_depth > 0 {
            self.mark_initialized();
            return;
        }
        self.emit_op(OpCode::DefineGlobal(global));
    }

    fn mark_initialized(&mut self) {
        let depth = self.current_compiler().scope_depth;
        if depth == 0 {
            return;
        }
        if let Some(last) = self.current_compiler_mut().locals.last_mut() {
            last.depth = Some(depth);
        }
    }

    fn statement(&mut self) {
        if self.matches(TokenType::Print) {
            self.print_statement();
        } else if self.matches(TokenType::For) {
            self.for_statement();
        } else if self.matches(TokenType::If) {
            self.if_statement();
        } else if self.matches(TokenType::Return) {
            self.return_statement();
        } else if self.matches(TokenType::While) {
            self.while_statement();
        } else if self.matches(TokenType::LeftBrace) {
            self.begin_scope();
            self.block();
            self.end_scope();
        } else {
            self.expression_statement();
        }
    }

    fn block(&mut self) {
        while !self.check(TokenType::RightBrace) && !self.check(TokenType::Eof) {
            self.declaration();
        }
        self.consume(TokenType::RightBrace, "Expect '}' after block.");
    }

    fn print_statement(&mut self) {
        self.expression();
        self.consume(TokenType::Semicolon, "Expect ';' after value.");
        self.emit_op(OpCode::Print);
    }

    fn return_statement(&mut self) {
        let func_type = self.current_compiler().function_type;
        if func_type == FunctionType::Script {
            self.error("Can't return from top-level code.");
        }

        if self.matches(TokenType::Semicolon) {
            self.emit_return();
        } else {
            if func_type == FunctionType::Initializer {
                self.error("Can't return a value from an initializer.");
            }
            self.expression();
            self.consume(TokenType::Semicolon, "Expect ';' after return value.");
            self.emit_op(OpCode::Return);
        }
    }

    fn expression_statement(&mut self) {
        self.expression();
        self.consume(TokenType::Semicolon, "Expect ';' after expression.");
        self.emit_op(OpCode::Pop);
    }

    fn if_statement(&mut self) {
        self.consume(TokenType::LeftParen, "Expect '(' after 'if'.");
        self.expression();
        self.consume(TokenType::RightParen, "Expect ')' after condition.");

        let then_jump = self.emit_jump(OpCode::JumpIfFalse(0));
        self.emit_op(OpCode::Pop);
        self.statement();

        let else_jump = self.emit_jump(OpCode::Jump(0));
        self.patch_jump(then_jump);
        self.emit_op(OpCode::Pop);

        if self.matches(TokenType::Else) {
            self.statement();
        }
        self.patch_jump(else_jump);
    }

    fn while_statement(&mut self) {
        let loop_start = self.current_chunk().op_count();
        self.consume(TokenType::LeftParen, "Expect '(' after 'while'.");
        self.expression();
        self.consume(TokenType::RightParen, "Expect ')' after condition.");

        let exit_jump = self.emit_jump(OpCode::JumpIfFalse(0));
        self.emit_op(OpCode::Pop);
        self.statement();
        self.emit_loop(loop_start);

        self.patch_jump(exit_jump);
        self.emit_op(OpCode::Pop);
    }

    fn for_statement(&mut self) {
        self.begin_scope();
        self.consume(TokenType::LeftParen, "Expect '(' after 'for'.");

        if self.matches(TokenType::Semicolon) {
            // No initializer.
        } else if self.matches(TokenType::Var) {
            self.var_declaration();
        } else {
            self.expression_statement();
        }

        let mut loop_start = self.current_chunk().op_count();
        let mut exit_jump = None;
        if !self.matches(TokenType::Semicolon) {
            self.expression();
            self.consume(TokenType::Semicolon, "Expect ';' after loop condition.");

            exit_jump = Some(self.emit_jump(OpCode::JumpIfFalse(0)));
            self.emit_op(OpCode::Pop);
        }

        if !self.matches(TokenType::RightParen) {
            let body_jump = self.emit_jump(OpCode::Jump(0));
            let increment_start = self.current_chunk().op_count();
            self.expression();
            self.emit_op(OpCode::Pop);
            self.consume(TokenType::RightParen, "Expect ')' after for clauses.");

            self.emit_loop(loop_start);
            loop_start = increment_start;
            self.patch_jump(body_jump);
        }

        self.statement();
        self.emit_loop(loop_start);

        if let Some(exit) = exit_jump {
            self.patch_jump(exit);
            self.emit_op(OpCode::Pop);
        }

        self.end_scope();
    }

    // --- Expressions ---

    fn expression(&mut self) {
        self.parse_precedence(Precedence::Assignment);
    }

    fn parse_precedence(&mut self, precedence: Precedence) {
        self.advance();
        let can_assign = precedence <= Precedence::Assignment;
        self.prefix_rule(self.previous.token_type, can_assign);

        while precedence <= Self::get_precedence(self.current.token_type) {
            self.advance();
            self.infix_rule(self.previous.token_type, can_assign);
        }

        if can_assign && self.matches(TokenType::Equal) {
            self.error("Invalid assignment target.");
        }
    }

    fn get_precedence(operator_type: TokenType) -> Precedence {
        match operator_type {
            TokenType::LeftParen | TokenType::Dot => Precedence::Call,
            TokenType::Minus | TokenType::Plus => Precedence::Term,
            TokenType::Slash | TokenType::Star => Precedence::Factor,
            TokenType::BangEqual | TokenType::EqualEqual => Precedence::Equality,
            TokenType::Greater
            | TokenType::GreaterEqual
            | TokenType::Less
            | TokenType::LessEqual => Precedence::Comparison,
            TokenType::And => Precedence::And,
            TokenType::Or => Precedence::Or,
            _ => Precedence::None,
        }
    }

    fn prefix_rule(&mut self, operator_type: TokenType, can_assign: bool) {
        match operator_type {
            TokenType::LeftParen => self.grouping(),
            TokenType::Minus | TokenType::Bang => self.unary(),
            TokenType::Number => self.number(),
            TokenType::True | TokenType::False | TokenType::Nil => self.literal(),
            TokenType::String => self.string(),
            TokenType::Identifier => self.variable(can_assign),
            TokenType::This => self.this_(),
            TokenType::Super => self.super_(),
            _ => self.error("Expect expression."),
        }
    }

    fn infix_rule(&mut self, operator_type: TokenType, can_assign: bool) {
        match operator_type {
            TokenType::Minus
            | TokenType::Plus
            | TokenType::Slash
            | TokenType::Star
            | TokenType::BangEqual
            | TokenType::EqualEqual
            | TokenType::Greater
            | TokenType::GreaterEqual
            | TokenType::Less
            | TokenType::LessEqual => self.binary(),
            TokenType::And => self.and_(),
            TokenType::Or => self.or_(),
            TokenType::LeftParen => self.call(),
            TokenType::Dot => self.dot(can_assign),
            _ => {}
        }
    }

    fn number(&mut self) {
        let val = self.previous.lexeme().parse::<f64>().unwrap();
        self.emit_constant(Value::Number(val));
    }

    fn string(&mut self) {
        let str_id = self.heap.intern_string(self.previous.lexeme());
        self.emit_constant(Value::Obj(str_id));
    }

    fn grouping(&mut self) {
        self.expression();
        self.consume(TokenType::RightParen, "Expect ')' after expression.");
    }

    fn literal(&mut self) {
        match self.previous.token_type {
            TokenType::True => self.emit_op(OpCode::True),
            TokenType::False => self.emit_op(OpCode::False),
            TokenType::Nil => self.emit_op(OpCode::Nil),
            _ => unreachable!(),
        }
    }

    fn unary(&mut self) {
        let operator_type = self.previous.token_type;
        self.parse_precedence(Precedence::Unary);

        match operator_type {
            TokenType::Minus => self.emit_op(OpCode::Negate),
            TokenType::Bang => self.emit_op(OpCode::Not),
            _ => unreachable!(),
        }
    }

    fn binary(&mut self) {
        let operator_type = self.previous.token_type;
        self.parse_precedence(Self::get_precedence(operator_type).next());

        match operator_type {
            TokenType::BangEqual => self.emit_ops(OpCode::Equal, OpCode::Not),
            TokenType::EqualEqual => self.emit_op(OpCode::Equal),
            TokenType::Greater => self.emit_op(OpCode::Greater),
            TokenType::GreaterEqual => self.emit_ops(OpCode::Less, OpCode::Not),
            TokenType::Less => self.emit_op(OpCode::Less),
            TokenType::LessEqual => self.emit_ops(OpCode::Greater, OpCode::Not),
            TokenType::Plus => self.emit_op(OpCode::Add),
            TokenType::Minus => self.emit_op(OpCode::Subtract),
            TokenType::Star => self.emit_op(OpCode::Multiply),
            TokenType::Slash => self.emit_op(OpCode::Divide),
            _ => unreachable!(),
        }
    }

    fn and_(&mut self) {
        let end_jump = self.emit_jump(OpCode::JumpIfFalse(0));
        self.emit_op(OpCode::Pop);
        self.parse_precedence(Precedence::And);
        self.patch_jump(end_jump);
    }

    fn or_(&mut self) {
        let else_jump = self.emit_jump(OpCode::JumpIfFalse(0));
        let end_jump = self.emit_jump(OpCode::Jump(0));

        self.patch_jump(else_jump);
        self.emit_op(OpCode::Pop);

        self.parse_precedence(Precedence::Or);
        self.patch_jump(end_jump);
    }

    fn call(&mut self) {
        let arg_count = self.argument_list();
        self.emit_op(OpCode::Call(arg_count));
    }

    fn argument_list(&mut self) -> usize {
        let mut arg_count = 0;
        if !self.check(TokenType::RightParen) {
            loop {
                self.expression();
                if arg_count == MAX_ARGS {
                    self.error("Can't have more than 255 arguments.");
                }
                arg_count += 1;
                if !self.matches(TokenType::Comma) {
                    break;
                }
            }
        }
        self.consume(TokenType::RightParen, "Expect ')' after arguments.");
        arg_count
    }

    fn dot(&mut self, can_assign: bool) {
        self.consume(TokenType::Identifier, "Expect property name after '.'.");
        let name = self.identifier_constant(self.previous.lexeme());

        if can_assign && self.matches(TokenType::Equal) {
            self.expression();
            self.emit_op(OpCode::SetProperty(name));
        } else if self.matches(TokenType::LeftParen) {
            let arg_count = self.argument_list();
            self.emit_op(OpCode::Invoke(name, arg_count));
        } else {
            self.emit_op(OpCode::GetProperty(name));
        }
    }

    fn this_(&mut self) {
        if self.class_compilers.is_empty() {
            self.error("Can't use 'this' outside of a class.");
            return;
        }
        self.variable(false);
    }

    fn super_(&mut self) {
        if self.class_compilers.is_empty() {
            self.error("Can't use 'super' outside of a class.");
        } else if !self.class_compilers.last().unwrap().has_superclass {
            self.error("Can't use 'super' in a class with no superclass.");
        }

        self.consume(TokenType::Dot, "Expect '.' after 'super'.");
        self.consume(TokenType::Identifier, "Expect superclass method name.");
        let name = self.identifier_constant(self.previous.lexeme());

        self.named_variable("this", false);
        if self.matches(TokenType::LeftParen) {
            let arg_count = self.argument_list();
            self.named_variable("super", false);
            self.emit_op(OpCode::SuperInvoke(name, arg_count));
        } else {
            self.named_variable("super", false);
            self.emit_op(OpCode::GetSuper(name));
        }
    }

    fn variable(&mut self, can_assign: bool) {
        let name = self.previous.lexeme();
        self.named_variable(name, can_assign);
    }

    fn named_variable(&mut self, name: &str, can_assign: bool) {
        let compiler_idx = self.compilers.len() - 1;
        let (get_op, set_op) = if let Some(arg) = self.resolve_local(compiler_idx, name) {
            (OpCode::GetLocal(arg), OpCode::SetLocal(arg))
        } else if let Some(arg) = self.resolve_upvalue(compiler_idx, name) {
            (OpCode::GetUpvalue(arg), OpCode::SetUpvalue(arg))
        } else {
            let arg = self.identifier_constant(name);
            (OpCode::GetGlobal(arg), OpCode::SetGlobal(arg))
        };

        if can_assign && self.matches(TokenType::Equal) {
            self.expression();
            self.emit_op(set_op);
        } else {
            self.emit_op(get_op);
        }
    }

    fn resolve_local(&mut self, compiler_idx: usize, name: &str) -> Option<usize> {
        let mut found = None;
        let mut uninitialized = false;

        for (i, local) in self.compilers[compiler_idx].locals.iter().enumerate().rev() {
            if local.name == name {
                if local.depth.is_none() {
                    uninitialized = true;
                }
                found = Some(i);
                break;
            }
        }

        if uninitialized {
            self.error("Can't read local variable in its own initializer.");
        }
        found
    }

    fn resolve_upvalue(&mut self, compiler_idx: usize, name: &str) -> Option<usize> {
        if compiler_idx == 0 {
            return None;
        }

        if let Some(local) = self.resolve_local(compiler_idx - 1, name) {
            self.compilers[compiler_idx - 1].locals[local].is_captured = true;
            return Some(self.add_upvalue(compiler_idx, local, true));
        }

        if let Some(upvalue) = self.resolve_upvalue(compiler_idx - 1, name) {
            return Some(self.add_upvalue(compiler_idx, upvalue, false));
        }

        None
    }

    fn add_upvalue(&mut self, compiler_idx: usize, index: usize, is_local: bool) -> usize {
        let upvalues = &mut self.compilers[compiler_idx].upvalues;
        for (i, uv) in upvalues.iter().enumerate() {
            if uv.index == index && uv.is_local == is_local {
                return i;
            }
        }

        if upvalues.len() == MAX_UPVALUES {
            self.error("Too many closure variables in function.");
            return 0;
        }

        upvalues.push(UpvalueDesc { index, is_local });
        let count = upvalues.len();
        self.compilers[compiler_idx].function.upvalue_count = count;
        count - 1
    }
}

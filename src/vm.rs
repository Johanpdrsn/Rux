use std::collections::HashMap;
use std::io::{self, Write};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::chunk::OpCode;
use crate::compiler::Compiler;
use crate::objects::{
    Heap, NativeFn, Obj, ObjBoundMethod, ObjClass, ObjClosure, ObjId, ObjInstance, ObjNative,
    ObjUpvalue, UpvalueLocation,
};
use crate::stack::Stack;
use crate::value::Value;

const FRAMES_MAX: usize = 64;

#[derive(Debug, Clone)]
struct CallFrame {
    closure: ObjId,
    ip: usize,
    slot_offset: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub enum InterpretError {
    CompileError,
    RuntimeError(String),
}

pub type InterpretResult<T = ()> = Result<T, InterpretError>;

#[derive(Debug)]
pub struct VM {
    pub heap: Heap,
    pub stack: Stack,
    frames: Vec<CallFrame>,
    globals: HashMap<ObjId, Value>,
    open_upvalues: Vec<ObjId>,
    init_string: ObjId,
}

fn clock_native(_args: &[Value]) -> Result<Value, String> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs_f64();
    Ok(Value::Number(secs))
}

impl VM {
    pub fn new() -> Self {
        let mut heap = Heap::new();
        let init_string = heap.intern_string("init");

        let mut vm = VM {
            heap,
            stack: Stack::new(),
            frames: Vec::with_capacity(FRAMES_MAX),
            globals: HashMap::new(),
            open_upvalues: Vec::new(),
            init_string,
        };

        vm.define_native("clock", 0, clock_native);
        vm
    }

    pub fn define_native(&mut self, name: &str, arity: usize, function: NativeFn) {
        let name_id = self.heap.intern_string(name);
        self.stack.push(Value::Obj(name_id));
        let native_id = self
            .heap
            .alloc(Obj::Native(ObjNative { arity, function }));
        self.stack.push(Value::Obj(native_id));
        self.globals.insert(name_id, Value::Obj(native_id));
        self.stack.pop();
        self.stack.pop();
    }

    pub fn interpret(&mut self, source: &str) -> InterpretResult<()> {
        let mut stdout = io::stdout();
        let mut stderr = io::stderr();
        self.interpret_with_io(source, &mut stdout, &mut stderr)
    }

    pub fn interpret_with_io(
        &mut self,
        source: &str,
        out: &mut dyn Write,
        err_out: &mut dyn Write,
    ) -> InterpretResult<()> {
        let func_id = match Compiler::compile(source, &mut self.heap, err_out) {
            Some(id) => id,
            None => return Err(InterpretError::CompileError),
        };

        self.stack.push(Value::Obj(func_id));
        self.maybe_gc();
        let closure_id = self.heap.alloc(Obj::Closure(ObjClosure {
            function: func_id,
            upvalues: Vec::new(),
        }));
        self.stack.pop();
        self.stack.push(Value::Obj(closure_id));
        if let Err(msg) = self.call_closure(closure_id, 0) {
            return Err(self.report_runtime_error(&msg, err_out));
        }

        self.run(out, err_out)
    }

    fn reset_stack(&mut self) {
        self.stack.clear();
        self.frames.clear();
        self.open_upvalues.clear();
    }

    fn report_runtime_error(&mut self, message: &str, err_out: &mut dyn Write) -> InterpretError {
        let _ = writeln!(err_out, "{}", message);

        for frame in self.frames.iter().rev() {
            let closure = self.heap.as_closure(frame.closure);
            let function = self.heap.as_function(closure.function);
            let instruction = frame.ip.saturating_sub(1);
            let line = function.chunk.get_line(instruction);
            let name = match function.name {
                Some(id) => format!("{}()", self.heap.as_string(id)),
                None => "script".to_string(),
            };
            let _ = writeln!(err_out, "[line {}] in {}", line, name);
        }

        self.reset_stack();
        InterpretError::RuntimeError(message.to_string())
    }

    fn maybe_gc(&mut self) {
        if self.heap.should_gc() {
            self.collect_garbage();
        }
    }

    pub fn collect_garbage(&mut self) {
        #[cfg(feature = "debug_log_gc")]
        eprintln!("-- gc begin");

        // Mark roots.
        for &val in self.stack.as_slice() {
            self.heap.mark_value(val);
        }
        for frame in &self.frames {
            self.heap.mark_object(frame.closure);
        }
        for &uv_id in &self.open_upvalues {
            self.heap.mark_object(uv_id);
        }
        for (&name_id, &val) in &self.globals {
            self.heap.mark_object(name_id);
            self.heap.mark_value(val);
        }
        self.heap.mark_object(self.init_string);

        // Trace, clear weak string references, and sweep.
        self.heap.trace_references();
        self.heap.remove_white_strings();
        self.heap.sweep();

        #[cfg(feature = "debug_log_gc")]
        eprintln!("-- gc end");
    }

    fn run(&mut self, out: &mut dyn Write, err_out: &mut dyn Write) -> InterpretResult<()> {
        loop {
            let frame_idx = self.frames.len() - 1;
            let (closure_id, ip, slot_offset) = {
                let frame = &self.frames[frame_idx];
                (frame.closure, frame.ip, frame.slot_offset)
            };
            let func_id = self.heap.as_closure(closure_id).function;

            #[cfg(feature = "debug_trace_execution")]
            {
                eprint!("          ");
                for &val in self.stack.as_slice() {
                    eprint!("[ {} ]", val.format(&self.heap));
                }
                eprintln!();
                let chunk = &self.heap.as_function(func_id).chunk;
                if ip < chunk.code.len() {
                    chunk.code[ip].disassemble(chunk, ip, &self.heap);
                }
            }

            let op = {
                let chunk = &self.heap.as_function(func_id).chunk;
                if ip >= chunk.code.len() {
                    return Err(self.report_runtime_error("Unexpected end of chunk.", err_out));
                }
                chunk.code[ip].clone()
            };

            self.frames[frame_idx].ip += 1;

            match op {
                OpCode::Constant(idx) => {
                    let constant = self.heap.as_function(func_id).chunk.read_constant(idx);
                    self.stack.push(constant);
                }
                OpCode::Nil => self.stack.push(Value::Nil),
                OpCode::True => self.stack.push(Value::Boolean(true)),
                OpCode::False => self.stack.push(Value::Boolean(false)),
                OpCode::Pop => {
                    self.stack.pop();
                }
                OpCode::GetLocal(slot) => {
                    let val = self.stack.get(slot_offset + slot);
                    self.stack.push(val);
                }
                OpCode::SetLocal(slot) => {
                    let val = self.stack.peek(0).expect("Stack underflow");
                    self.stack.set(slot_offset + slot, val);
                }
                OpCode::GetGlobal(name_idx) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    if let Some(&val) = self.globals.get(&name_id) {
                        self.stack.push(val);
                    } else {
                        let msg = format!("Undefined variable '{}'.", self.heap.as_string(name_id));
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::DefineGlobal(name_idx) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    let val = self.stack.peek(0).expect("Stack underflow");
                    self.globals.insert(name_id, val);
                    self.stack.pop();
                }
                OpCode::SetGlobal(name_idx) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    if self.globals.contains_key(&name_id) {
                        let val = self.stack.peek(0).expect("Stack underflow");
                        self.globals.insert(name_id, val);
                    } else {
                        let msg = format!("Undefined variable '{}'.", self.heap.as_string(name_id));
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::GetUpvalue(slot) => {
                    let uv_id = self.heap.as_closure(closure_id).upvalues[slot];
                    let val = match self.heap.as_upvalue(uv_id).location {
                        UpvalueLocation::Open(stack_slot) => self.stack.get(stack_slot),
                        UpvalueLocation::Closed(val) => val,
                    };
                    self.stack.push(val);
                }
                OpCode::SetUpvalue(slot) => {
                    let val = self.stack.peek(0).expect("Stack underflow");
                    let uv_id = self.heap.as_closure(closure_id).upvalues[slot];
                    match self.heap.as_upvalue(uv_id).location {
                        UpvalueLocation::Open(stack_slot) => self.stack.set(stack_slot, val),
                        UpvalueLocation::Closed(_) => {
                            self.heap.as_upvalue_mut(uv_id).location = UpvalueLocation::Closed(val);
                        }
                    }
                }
                OpCode::GetProperty(name_idx) => {
                    let receiver = self.stack.peek(0).expect("Stack underflow");
                    let Some(inst_id) = receiver
                        .as_obj()
                        .filter(|&id| matches!(self.heap.get(id), Obj::Instance(_)))
                    else {
                        return Err(
                            self.report_runtime_error("Only instances have properties.", err_out)
                        );
                    };

                    let name_id = self.read_string_constant(func_id, name_idx);
                    let field_val = self.heap.as_instance(inst_id).fields.get(&name_id).copied();
                    if let Some(val) = field_val {
                        self.stack.pop();
                        self.stack.push(val);
                    } else {
                        let class_id = self.heap.as_instance(inst_id).class;
                        if let Err(msg) = self.bind_method(class_id, name_id) {
                            return Err(self.report_runtime_error(&msg, err_out));
                        }
                    }
                }
                OpCode::SetProperty(name_idx) => {
                    let receiver = self.stack.peek(1).expect("Stack underflow");
                    let Some(inst_id) = receiver
                        .as_obj()
                        .filter(|&id| matches!(self.heap.get(id), Obj::Instance(_)))
                    else {
                        return Err(
                            self.report_runtime_error("Only instances have fields.", err_out)
                        );
                    };

                    let name_id = self.read_string_constant(func_id, name_idx);
                    let val = self.stack.pop().expect("Stack underflow");
                    self.stack.pop(); // instance
                    self.heap
                        .as_instance_mut(inst_id)
                        .fields
                        .insert(name_id, val);
                    self.stack.push(val);
                }
                OpCode::GetSuper(name_idx) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    let superclass_id = self
                        .stack
                        .peek(0)
                        .expect("Stack underflow")
                        .as_obj()
                        .expect("Superclass must be an ObjId");

                    let Some(&method_id) = self.heap.as_class(superclass_id).methods.get(&name_id)
                    else {
                        let msg = format!("Undefined property '{}'.", self.heap.as_string(name_id));
                        return Err(self.report_runtime_error(&msg, err_out));
                    };

                    self.maybe_gc();
                    self.stack.pop(); // superclass
                    let receiver = self.stack.pop().expect("Stack underflow");
                    let bound = self.heap.alloc(Obj::BoundMethod(ObjBoundMethod {
                        receiver,
                        method: method_id,
                    }));
                    self.stack.push(Value::Obj(bound));
                }
                OpCode::Equal => {
                    let b = self.stack.pop().expect("Stack underflow");
                    let a = self.stack.pop().expect("Stack underflow");
                    self.stack.push(Value::Boolean(a == b));
                }
                OpCode::Greater => {
                    if let Err(msg) = self.binary_op(|a, b| Value::Boolean(a > b)) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::Less => {
                    if let Err(msg) = self.binary_op(|a, b| Value::Boolean(a < b)) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::Add => {
                    let b = self.stack.peek(0).expect("Stack underflow");
                    let a = self.stack.peek(1).expect("Stack underflow");
                    match (a, b) {
                        (Value::Number(na), Value::Number(nb)) => {
                            self.stack.pop();
                            self.stack.pop();
                            self.stack.push(Value::Number(na + nb));
                        }
                        (Value::Obj(aid), Value::Obj(bid))
                            if self.heap.is_string(aid) && self.heap.is_string(bid) =>
                        {
                            let mut combined = String::with_capacity(
                                self.heap.as_string(aid).len() + self.heap.as_string(bid).len(),
                            );
                            combined.push_str(self.heap.as_string(aid));
                            combined.push_str(self.heap.as_string(bid));
                            self.maybe_gc();
                            let str_id = self.heap.intern_owned_string(combined);
                            self.stack.pop();
                            self.stack.pop();
                            self.stack.push(Value::Obj(str_id));
                        }
                        _ => {
                            return Err(self.report_runtime_error(
                                "Operands must be two numbers or two strings.",
                                err_out,
                            ));
                        }
                    }
                }
                OpCode::Subtract => {
                    if let Err(msg) = self.binary_op(|a, b| Value::Number(a - b)) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::Multiply => {
                    if let Err(msg) = self.binary_op(|a, b| Value::Number(a * b)) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::Divide => {
                    if let Err(msg) = self.binary_op(|a, b| Value::Number(a / b)) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::Not => {
                    let val = self.stack.pop().expect("Stack underflow");
                    self.stack.push(Value::Boolean(val.is_falsey()));
                }
                OpCode::Negate => match self.stack.peek(0).expect("Stack underflow").as_number() {
                    Some(n) => {
                        self.stack.pop();
                        self.stack.push(Value::Number(-n));
                    }
                    None => {
                        return Err(
                            self.report_runtime_error("Operand must be a number.", err_out)
                        );
                    }
                },
                OpCode::Print => {
                    let val = self.stack.pop().expect("Stack underflow");
                    let _ = writeln!(out, "{}", val.format(&self.heap));
                }
                OpCode::Jump(offset) => {
                    self.frames[frame_idx].ip += offset;
                }
                OpCode::JumpIfFalse(offset) => {
                    if self.stack.peek(0).expect("Stack underflow").is_falsey() {
                        self.frames[frame_idx].ip += offset;
                    }
                }
                OpCode::Loop(offset) => {
                    self.frames[frame_idx].ip -= offset;
                }
                OpCode::Call(arg_count) => {
                    let callee = self.stack.peek(arg_count).expect("Stack underflow");
                    if let Err(msg) = self.call_value(callee, arg_count) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::Invoke(name_idx, arg_count) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    if let Err(msg) = self.invoke(name_id, arg_count) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::SuperInvoke(name_idx, arg_count) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    let superclass_id = self
                        .stack
                        .pop()
                        .expect("Stack underflow")
                        .as_obj()
                        .expect("Superclass must be an ObjId");
                    if let Err(msg) = self.invoke_from_class(superclass_id, name_id, arg_count) {
                        return Err(self.report_runtime_error(&msg, err_out));
                    }
                }
                OpCode::Closure(func_const_idx, upvalue_descs) => {
                    let target_func_id = self
                        .heap
                        .as_function(func_id)
                        .chunk
                        .read_constant(func_const_idx)
                        .as_obj()
                        .expect("Closure constant must be a function");

                    let mut upvalues = Vec::with_capacity(upvalue_descs.len());
                    for uv in upvalue_descs.iter() {
                        if uv.is_local {
                            let uv_id = self.capture_upvalue(slot_offset + uv.index);
                            upvalues.push(uv_id);
                        } else {
                            let uv_id = self.heap.as_closure(closure_id).upvalues[uv.index];
                            upvalues.push(uv_id);
                        }
                    }

                    self.maybe_gc();
                    let new_closure_id = self.heap.alloc(Obj::Closure(ObjClosure {
                        function: target_func_id,
                        upvalues,
                    }));
                    self.stack.push(Value::Obj(new_closure_id));
                }
                OpCode::CloseUpvalue => {
                    self.close_upvalues(self.stack.len() - 1);
                    self.stack.pop();
                }
                OpCode::Return => {
                    let result = self.stack.pop().expect("Stack underflow");
                    self.close_upvalues(slot_offset);
                    self.frames.pop();
                    if self.frames.is_empty() {
                        self.stack.pop(); // script closure
                        return Ok(());
                    }
                    self.stack.truncate(slot_offset);
                    self.stack.push(result);
                }
                OpCode::Class(name_idx) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    self.maybe_gc();
                    let class_id = self.heap.alloc(Obj::Class(ObjClass {
                        name: name_id,
                        methods: HashMap::new(),
                    }));
                    self.stack.push(Value::Obj(class_id));
                }
                OpCode::Inherit => {
                    let superclass = self.stack.peek(1).expect("Stack underflow");
                    let Some(super_id) = superclass
                        .as_obj()
                        .filter(|&id| matches!(self.heap.get(id), Obj::Class(_)))
                    else {
                        return Err(
                            self.report_runtime_error("Superclass must be a class.", err_out)
                        );
                    };

                    let subclass_id = self
                        .stack
                        .peek(0)
                        .expect("Stack underflow")
                        .as_obj()
                        .expect("Subclass must be a class");

                    let inherited_methods = self.heap.as_class(super_id).methods.clone();
                    self.heap
                        .as_class_mut(subclass_id)
                        .methods
                        .extend(inherited_methods);
                    self.stack.pop(); // Subclass.
                }
                OpCode::Method(name_idx) => {
                    let name_id = self.read_string_constant(func_id, name_idx);
                    let method_id = self
                        .stack
                        .peek(0)
                        .expect("Stack underflow")
                        .as_obj()
                        .expect("Method must be a closure");
                    let class_id = self
                        .stack
                        .peek(1)
                        .expect("Stack underflow")
                        .as_obj()
                        .expect("Target must be a class");
                    self.heap
                        .as_class_mut(class_id)
                        .methods
                        .insert(name_id, method_id);
                    self.stack.pop();
                }
            }
        }
    }

    fn read_string_constant(&self, func_id: ObjId, idx: usize) -> ObjId {
        self.heap
            .as_function(func_id)
            .chunk
            .read_constant(idx)
            .as_obj()
            .expect("Expected string constant")
    }

    fn binary_op<F>(&mut self, op: F) -> Result<(), String>
    where
        F: FnOnce(f64, f64) -> Value,
    {
        let b = self.stack.peek(0).and_then(|v| v.as_number());
        let a = self.stack.peek(1).and_then(|v| v.as_number());
        match (a, b) {
            (Some(a), Some(b)) => {
                self.stack.pop();
                self.stack.pop();
                self.stack.push(op(a, b));
                Ok(())
            }
            _ => Err("Operands must be numbers.".to_string()),
        }
    }

    fn call_value(&mut self, callee: Value, arg_count: usize) -> Result<(), String> {
        let Some(obj_id) = callee.as_obj() else {
            return Err("Can only call functions and classes.".to_string());
        };

        match self.heap.get(obj_id) {
            Obj::BoundMethod(bound) => {
                let receiver = bound.receiver;
                let method = bound.method;
                let target_slot = self.stack.len() - 1 - arg_count;
                self.stack.set(target_slot, receiver);
                self.call_closure(method, arg_count)
            }
            Obj::Class(class) => {
                let initializer = class.methods.get(&self.init_string).copied();
                self.maybe_gc();
                let inst_id = self.heap.alloc(Obj::Instance(ObjInstance {
                    class: obj_id,
                    fields: HashMap::new(),
                }));
                let target_slot = self.stack.len() - 1 - arg_count;
                self.stack.set(target_slot, Value::Obj(inst_id));
                if let Some(init_id) = initializer {
                    self.call_closure(init_id, arg_count)
                } else if arg_count != 0 {
                    Err(format!("Expected 0 arguments but got {}.", arg_count))
                } else {
                    Ok(())
                }
            }
            Obj::Closure(_) => self.call_closure(obj_id, arg_count),
            Obj::Native(native) => {
                if arg_count != native.arity {
                    return Err(format!(
                        "Expected {} arguments but got {}.",
                        native.arity, arg_count
                    ));
                }
                let func = native.function;
                let args_start = self.stack.len() - arg_count;
                let result = func(&self.stack.as_slice()[args_start..])?;
                self.stack.truncate(args_start - 1);
                self.stack.push(result);
                Ok(())
            }
            _ => Err("Can only call functions and classes.".to_string()),
        }
    }

    fn call_closure(&mut self, closure_id: ObjId, arg_count: usize) -> Result<(), String> {
        let func_id = self.heap.as_closure(closure_id).function;
        let arity = self.heap.as_function(func_id).arity;

        if arg_count != arity {
            return Err(format!(
                "Expected {} arguments but got {}.",
                arity, arg_count
            ));
        }

        if self.frames.len() == FRAMES_MAX {
            return Err("Stack overflow.".to_string());
        }

        let slot_offset = self.stack.len() - arg_count - 1;
        self.frames.push(CallFrame {
            closure: closure_id,
            ip: 0,
            slot_offset,
        });
        Ok(())
    }

    fn invoke(&mut self, name_id: ObjId, arg_count: usize) -> Result<(), String> {
        let receiver = self.stack.peek(arg_count).expect("Stack underflow");
        let Some(inst_id) = receiver
            .as_obj()
            .filter(|&id| matches!(self.heap.get(id), Obj::Instance(_)))
        else {
            return Err("Only instances have methods.".to_string());
        };

        if let Some(&field_val) = self.heap.as_instance(inst_id).fields.get(&name_id) {
            let target_slot = self.stack.len() - 1 - arg_count;
            self.stack.set(target_slot, field_val);
            return self.call_value(field_val, arg_count);
        }

        let class_id = self.heap.as_instance(inst_id).class;
        self.invoke_from_class(class_id, name_id, arg_count)
    }

    fn invoke_from_class(
        &mut self,
        class_id: ObjId,
        name_id: ObjId,
        arg_count: usize,
    ) -> Result<(), String> {
        let Some(&method_id) = self.heap.as_class(class_id).methods.get(&name_id) else {
            return Err(format!(
                "Undefined property '{}'.",
                self.heap.as_string(name_id)
            ));
        };
        self.call_closure(method_id, arg_count)
    }

    fn bind_method(&mut self, class_id: ObjId, name_id: ObjId) -> Result<(), String> {
        let Some(&method_id) = self.heap.as_class(class_id).methods.get(&name_id) else {
            return Err(format!(
                "Undefined property '{}'.",
                self.heap.as_string(name_id)
            ));
        };

        self.maybe_gc();
        let receiver = self.stack.peek(0).expect("Stack underflow");
        let bound = self.heap.alloc(Obj::BoundMethod(ObjBoundMethod {
            receiver,
            method: method_id,
        }));
        self.stack.pop();
        self.stack.push(Value::Obj(bound));
        Ok(())
    }

    fn capture_upvalue(&mut self, stack_slot: usize) -> ObjId {
        // open_upvalues is kept sorted ascending by stack slot.
        let mut insert_pos = self.open_upvalues.len();
        for i in (0..self.open_upvalues.len()).rev() {
            let uv_id = self.open_upvalues[i];
            if let UpvalueLocation::Open(slot) = self.heap.as_upvalue(uv_id).location {
                if slot == stack_slot {
                    return uv_id;
                }
                if slot < stack_slot {
                    insert_pos = i + 1;
                    break;
                }
                insert_pos = i;
            }
        }

        self.maybe_gc();
        let new_uv = self.heap.alloc(Obj::Upvalue(ObjUpvalue {
            location: UpvalueLocation::Open(stack_slot),
        }));
        self.open_upvalues.insert(insert_pos, new_uv);
        new_uv
    }

    fn close_upvalues(&mut self, last_slot: usize) {
        while let Some(&uv_id) = self.open_upvalues.last() {
            let slot = match self.heap.as_upvalue(uv_id).location {
                UpvalueLocation::Open(s) => s,
                UpvalueLocation::Closed(_) => {
                    self.open_upvalues.pop();
                    continue;
                }
            };
            if slot >= last_slot {
                let val = self.stack.get(slot);
                self.heap.as_upvalue_mut(uv_id).location = UpvalueLocation::Closed(val);
                self.open_upvalues.pop();
            } else {
                break;
            }
        }
    }
}

impl Default for VM {
    fn default() -> Self {
        Self::new()
    }
}

use crate::objects::Heap;
use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpvalueDesc {
    pub index: usize,
    pub is_local: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OpCode {
    Constant(usize),
    Nil,
    True,
    False,
    Pop,
    GetLocal(usize),
    SetLocal(usize),
    GetGlobal(usize),
    DefineGlobal(usize),
    SetGlobal(usize),
    GetUpvalue(usize),
    SetUpvalue(usize),
    GetProperty(usize),
    SetProperty(usize),
    GetSuper(usize),
    Equal,
    Greater,
    Less,
    Add,
    Subtract,
    Multiply,
    Divide,
    Not,
    Negate,
    Print,
    Jump(usize),
    JumpIfFalse(usize),
    Loop(usize),
    Call(usize),
    Invoke(usize, usize),
    SuperInvoke(usize, usize),
    Closure(usize, Box<[UpvalueDesc]>),
    CloseUpvalue,
    Return,
    Class(usize),
    Inherit,
    Method(usize),
}

impl OpCode {
    pub fn disassemble(&self, chunk: &Chunk, offset: usize, heap: &Heap) {
        eprint!("{:04} ", offset);

        if offset > 0 && chunk.lines.get(offset) == chunk.lines.get(offset - 1) {
            eprint!("   | ");
        } else {
            eprint!("{:4} ", chunk.get_line(offset));
        }

        match self {
            OpCode::Constant(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_CONSTANT",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::GetGlobal(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_GET_GLOBAL",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::DefineGlobal(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_DEFINE_GLOBAL",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::SetGlobal(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_SET_GLOBAL",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::GetProperty(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_GET_PROPERTY",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::SetProperty(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_SET_PROPERTY",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::GetSuper(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_GET_SUPER",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::Class(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_CLASS",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::Method(idx) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_METHOD",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::GetLocal(slot) => eprintln!("{:<16} {:4}", "OP_GET_LOCAL", slot),
            OpCode::SetLocal(slot) => eprintln!("{:<16} {:4}", "OP_SET_LOCAL", slot),
            OpCode::GetUpvalue(slot) => eprintln!("{:<16} {:4}", "OP_GET_UPVALUE", slot),
            OpCode::SetUpvalue(slot) => eprintln!("{:<16} {:4}", "OP_SET_UPVALUE", slot),
            OpCode::Jump(jump) => {
                eprintln!("{:<16} {:4} -> {}", "OP_JUMP", offset, offset + 1 + jump);
            }
            OpCode::JumpIfFalse(jump) => {
                eprintln!(
                    "{:<16} {:4} -> {}",
                    "OP_JUMP_IF_FALSE",
                    offset,
                    offset + 1 + jump
                );
            }
            OpCode::Loop(jump) => {
                eprintln!(
                    "{:<16} {:4} -> {}",
                    "OP_LOOP",
                    offset,
                    (offset + 1).saturating_sub(*jump)
                );
            }
            OpCode::Call(arg_count) => eprintln!("{:<16} {:4}", "OP_CALL", arg_count),
            OpCode::Invoke(idx, arg_count) => {
                eprintln!(
                    "{:<16} ({} args) {:4} '{}'",
                    "OP_INVOKE",
                    arg_count,
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::SuperInvoke(idx, arg_count) => {
                eprintln!(
                    "{:<16} ({} args) {:4} '{}'",
                    "OP_SUPER_INVOKE",
                    arg_count,
                    idx,
                    chunk.constants[*idx].format(heap)
                );
            }
            OpCode::Closure(idx, upvalues) => {
                eprintln!(
                    "{:<16} {:4} '{}'",
                    "OP_CLOSURE",
                    idx,
                    chunk.constants[*idx].format(heap)
                );
                for uv in upvalues.iter() {
                    let kind = if uv.is_local { "local" } else { "upvalue" };
                    eprintln!("{:04}    |                     {} {}", offset, kind, uv.index);
                }
            }
            op => eprintln!("{:?}", op),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub code: Vec<OpCode>,
    pub constants: Vec<Value>,
    pub lines: Vec<u32>,
}

impl Chunk {
    pub fn new() -> Self {
        Chunk {
            code: vec![],
            constants: vec![],
            lines: vec![],
        }
    }

    pub fn write(&mut self, op: OpCode, line: u32) {
        self.code.push(op);
        self.lines.push(line);
    }

    pub fn add_constant(&mut self, value: Value) -> usize {
        self.constants.push(value);
        self.constants.len() - 1
    }

    pub fn read_constant(&self, offset: usize) -> Value {
        self.constants[offset]
    }

    pub fn get_line(&self, offset: usize) -> u32 {
        self.lines.get(offset).copied().unwrap_or(0)
    }

    #[allow(dead_code)]
    pub fn disassemble(&self, name: &str, heap: &Heap) {
        eprintln!("== {} ==", name);
        for (offset, op) in self.code.iter().enumerate() {
            op.disassemble(self, offset, heap);
        }
    }

    pub fn op_count(&self) -> usize {
        self.code.len()
    }

    pub fn op_patch(&mut self, op_offset: usize, new_op: OpCode) {
        self.code[op_offset] = new_op;
    }
}

impl Default for Chunk {
    fn default() -> Self {
        Self::new()
    }
}

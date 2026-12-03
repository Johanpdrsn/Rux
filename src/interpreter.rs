use std::io::Write;

use crate::vm::{InterpretResult, VM};

pub struct Interpreter {
    vm: VM,
}

impl Interpreter {
    pub fn new() -> Self {
        Self { vm: VM::new() }
    }

    pub fn interpret(&mut self, source: &str) -> InterpretResult<()> {
        self.vm.interpret(source)
    }

    pub fn interpret_with_io(
        &mut self,
        source: &str,
        out: &mut dyn Write,
        err_out: &mut dyn Write,
    ) -> InterpretResult<()> {
        self.vm.interpret_with_io(source, out, err_out)
    }

    pub fn vm(&self) -> &VM {
        &self.vm
    }

    pub fn vm_mut(&mut self) -> &mut VM {
        &mut self.vm
    }
}

impl Default for Interpreter {
    fn default() -> Self {
        Self::new()
    }
}

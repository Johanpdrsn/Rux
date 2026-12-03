use std::{
    env, fs,
    io::{self, Write},
    process,
};

use rux::{interpreter::Interpreter, vm::InterpretError};

fn main() {
    let args: Vec<String> = env::args().collect();
    match args.len() {
        1 => repl(),
        2 => run_file(&args[1]),
        _ => {
            eprintln!("Usage: rux [path]");
            process::exit(64);
        }
    }
}

fn run_file(path: &str) {
    let contents = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Could not open file \"{}\": {}", path, err);
            process::exit(74);
        }
    };

    let mut interpreter = Interpreter::new();
    match interpreter.interpret(&contents) {
        Ok(()) => {}
        Err(InterpretError::CompileError) => process::exit(65),
        Err(InterpretError::RuntimeError(_)) => process::exit(70),
    }
}

fn repl() {
    let stdin = io::stdin();
    let mut interpreter = Interpreter::new();

    loop {
        print!("> ");
        if io::stdout().flush().is_err() {
            break;
        }

        let mut line = String::new();
        match stdin.read_line(&mut line) {
            Ok(0) => {
                println!();
                break;
            }
            Ok(_) => {
                let _ = interpreter.interpret(&line);
            }
            Err(error) => {
                eprintln!("error: {}", error);
                break;
            }
        }
    }
}

//! Stdio harness for exercising the Rust API directly, including its fixture oracle.
use octo_core::fixture::Runtime;
use std::io::{self, BufRead, Read, Write};
fn main() -> io::Result<()> {
    let [option]: [String; 1] = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut runtime = Runtime::start(&option).ok_or(io::ErrorKind::InvalidInput)?;
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut input).take(65537).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.pop() != Some(b'\n') {
            return Err(io::ErrorKind::InvalidData.into());
        }
        writeln!(output, "{}", runtime.call(&line))?;
        output.flush()?;
    }
}

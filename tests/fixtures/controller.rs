//! Native fixture. Record each request before returning its scripted response.
use std::{
    fs,
    io::{self, BufRead, Write},
};
fn main() -> io::Result<()> {
    let path = std::env::current_exe()?;
    let responses = fs::read_to_string(path.with_extension("replies"))?;
    let mut requests = io::stdin().lock().lines();
    let mut log = fs::File::create(path.with_extension("requests"))?;
    let mut output = io::stdout().lock();
    for response in responses.lines() {
        let Some(line) = requests.next() else { break };
        writeln!(log, "{}", line?)?;
        writeln!(output, "{response}")?;
        output.flush()?;
    }
    Ok(())
}

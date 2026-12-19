//! Prints a Beancount file in canonical layout: `cargo run --example format_file -- FILE`.

fn main() {
    let path = std::env::args().nth(1).expect("usage: format_file FILE");
    let text = std::fs::read_to_string(path).expect("cannot read the file");
    print!("{}", beanrs::syntax::format(&beanrs::syntax::parse(&text)));
}

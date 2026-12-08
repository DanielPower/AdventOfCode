// 2026 day 4, part 1: https://adventofcode.com/2026/day/4
use std::io::Read;

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("reading stdin");
    println!("{}", solve(&input));
}

fn barcode_cost(barcode: Vec<char>) -> usize {
    'ps: for pattern_size in 1..barcode.len() {
        for i in 0..pattern_size {
            let mut pattern_char = barcode[i];
            for j in (i..barcode.len()).step_by(pattern_size) {
                let current = barcode[j];
                if current == '?' {
                    continue;
                }
                if pattern_char == '?' {
                    pattern_char = current;
                } else if current != pattern_char {
                    continue 'ps;
                }
            }
        }
        return pattern_size;
    }
    barcode.len()
}

fn solve(input: &str) -> usize {
    let barcodes: Vec<&str> = input.trim().split('\n').collect();
    let mut cost = 0;
    for barcode in barcodes {
        cost += barcode_cost(barcode.chars().collect());
    }
    cost
}

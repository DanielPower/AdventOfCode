// 2026 day 2, part 1: https://adventofcode.com/2026/day/2
use std::io::Read;

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("reading stdin");
    println!("{}", solve(&input));
}

fn get_distance(position: i64, char: char) -> i64 {
    let next_index: i64 = match char {
        'r' => 0,
        'o' => 1,
        'y' => 2,
        'g' => 3,
        'b' => 4,
        'v' => 5,
        _ => panic!("unexpected char `{}`", char),
    };
    let distance = (next_index - position).rem_euclid(6);
    if distance > 0 { distance } else { 6 }
}

fn solve(input: &str) -> i64 {
    let chars = input.trim().chars();
    chars.fold(0, |acc, e| acc + get_distance(acc, e))
}

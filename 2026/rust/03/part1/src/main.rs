// 2026 day 3, part 1: https://adventofcode.com/2026/day/3
use std::{collections::BTreeSet, io::Read};

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("reading stdin");
    println!("{}", solve(&input));
}

fn solve(input: &str) -> usize {
    let mut trees: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut width = 0;
    for (y, line) in input.lines().enumerate() {
        width = line.len();
        for (x, char) in line.chars().enumerate() {
            if char == '#' {
                trees.insert((x, y));
            }
        }
    }

    let mut boxes = 0;
    for &(x1, y1) in &trees {
        for size in 1..width - x1 {
            if trees.contains(&(x1 + size, y1))
                && trees.contains(&(x1, y1 + size))
                && trees.contains(&(x1 + size, y1 + size))
            {
                boxes += 1;
            }
        }
    }
    boxes
}

// 2026 day 3, part 2: https://adventofcode.com/2026/day/3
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
    for (y, line) in input.lines().enumerate() {
        for (x, char) in line.chars().enumerate() {
            if char == '#' {
                trees.insert((x, y));
            }
        }
    }

    let mut boxes = 0;
    while trees.len() > 0 {
        let tree1 = trees.pop_first().unwrap();
        for tree2 in &trees {
            if tree2.0 < tree1.0 || tree2.1 > tree1.1 {
                continue;
            }
            let dx = tree2.0 - tree1.0;
            let dy = tree2.1 - tree1.1;
            let tree3 = (tree2.0 - dy, tree2.1 + dx);
            let tree4 = (tree1.0 - dy, tree1.1 + dx);
            if trees.contains(&tree3) && trees.contains(&tree4) {
                boxes += 1;
            }
        }
    }
    boxes
}

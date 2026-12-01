// 2026 day 1, part 2: https://adventofcode.com/2026/day/1
use std::{collections::HashMap, io::Read};

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("reading stdin");
    println!("{}", solve(&input));
}

fn solve(input: &str) -> i64 {
    let mut ids: HashMap<i64, i64> = HashMap::new();
    for line in input.lines() {
        let num: i64 = line.parse().unwrap();
        let prev = match ids.get(&num) {
            Some(&i) => i,
            None => 0,
        };
        ids.insert(num, prev + 1);
    }
    println!("{:?}", ids);
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort_by(|(_k1, v1), (_k2, v2)| v1.partial_cmp(v2).unwrap());
    ids[0].0 * ids[1].0 * ids[2].0
}

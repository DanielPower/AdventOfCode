// 2026 day 2, part 2: https://adventofcode.com/2026/day/2
use std::io::Read;

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("reading stdin");
    println!("{}", solve(&input));
}

fn solve(input: &str) -> i64 {
    let mut letters: [i64; 6] = [0, 0, 0, 0, 0, 0];
    let chars = input.trim().chars();
    for char in chars {
        let index = match char {
            'r' => 0,
            'o' => 1,
            'y' => 2,
            'g' => 3,
            'b' => 4,
            'v' => 5,
            _ => panic!("unexpected char `{}`", char),
        };
        letters[index] += 1;
    }

    let mut position = 0;
    while letters.iter().any(|&x| x > 0) {
        for distance in (1_i64..=6).rev() {
            let letter = ((position + distance) % 6) as usize;
            if letters[letter] > 0 {
                letters[letter] -= 1;
                position += distance;
                break;
            }
        }
    }
    position
}

// {{year}} day {{day}}, part {{part}}: https://adventofcode.com/{{year}}/day/{{day}}
const input = await new Response(Bun.stdin.stream()).text();
const lines = input.trimEnd().split("\n");

console.log(lines.length);

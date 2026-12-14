import { readFileSync } from "node:fs";

const { notes } = JSON.parse(readFileSync(process.argv[2], "utf8"));
if (typeof notes !== "string" || !notes.trim()) throw Error("Missing release notes");

const link = "**[Latest README and screenshots](https://github.com/anton-chernokulskyi/climit/blob/main/README.md)**";
const body = notes.split("\n").filter((line) => line.trim() !== link).join("\n").trim();
console.log(link + "\n\n" + body);

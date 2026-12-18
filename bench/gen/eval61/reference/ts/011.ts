const k = Number(process.argv[2]);
const text = process.argv[3];
let out = "";
for (const ch of text) {
  const c = ch.charCodeAt(0);
  out += c >= 97 && c <= 122 ? String.fromCharCode(97 + ((c - 97 + k) % 26)) : ch;
}
console.log(out);

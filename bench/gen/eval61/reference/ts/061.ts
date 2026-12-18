const st: number[] = [];
for (const a of process.argv.slice(2)) {
  if ("+-*/".includes(a) && a.length === 1) {
    const b = st.pop()!;
    const x = st.pop()!;
    st.push(a === "+" ? x + b : a === "-" ? x - b : a === "*" ? x * b : Math.trunc(x / b));
  } else {
    st.push(Number(a));
  }
}
console.log(st.pop());

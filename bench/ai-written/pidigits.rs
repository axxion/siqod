const BASE: u64 = 1_000_000_000;
#[derive(Clone)]
struct Big(Vec<u64>);
impl Big {
    fn trim(&mut self) {
        while self.0.last() == Some(&0) {
            self.0.pop();
        }
    }
    fn div(&mut self, d: u64) {
        let mut carry = 0;
        for v in self.0.iter_mut().rev() {
            let a = carry * BASE + *v;
            *v = a / d;
            carry = a % d
        }
        self.trim()
    }
    fn mul(&mut self, k: u64) {
        let mut carry = 0;
        for v in &mut self.0 {
            let x = *v * k + carry;
            *v = x % BASE;
            carry = x / BASE
        }
        if carry > 0 {
            self.0.push(carry)
        }
    }
    fn accumulate(&mut self, rhs: &Self, sign: i64) {
        self.0.resize(self.0.len().max(rhs.0.len()), 0);
        let mut carry = 0;
        for (i, v) in self.0.iter_mut().enumerate() {
            let x = *v as i64 + sign * rhs.0.get(i).copied().unwrap_or(0) as i64 + carry;
            *v = x.rem_euclid(BASE as i64) as u64;
            carry = x.div_euclid(BASE as i64)
        }
        assert!(carry >= 0);
        if carry > 0 {
            self.0.push(carry as u64)
        }
        self.trim()
    }
}
fn atan_inv(scale: &Big, x: u64) -> Big {
    let mut term = scale.clone();
    term.div(x);
    let mut total = Big(vec![]);
    let mut k = 1;
    while !term.0.is_empty() {
        let mut part = term.clone();
        part.div(k);
        total.accumulate(&part, if k % 4 == 1 { 1 } else { -1 });
        term.div(x * x);
        k += 2
    }
    total
}
fn main() {
    let n = std::env::args().nth(1).unwrap().parse::<usize>().unwrap();
    let e = n + 15;
    let mut scale = Big(vec![0; e / 9]);
    scale.0.push(10u64.pow((e % 9) as u32));
    let mut a = atan_inv(&scale, 5);
    a.mul(16);
    let mut b = atan_inv(&scale, 239);
    b.mul(4);
    a.accumulate(&b, -1);
    let s: String = a.0.iter().rev().map(|x| format!("{x:09}")).collect();
    println!("{}", &s.trim_start_matches('0')[..n])
}

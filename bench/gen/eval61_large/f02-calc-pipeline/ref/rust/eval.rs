use crate::parser::Node;

fn divide(x: i64, y: i64) -> Result<i64, String> {
    if y == 0 {
        return Err("division by zero".to_string());
    }
    let q = x.abs() / y.abs();
    Ok(if (x < 0) == (y < 0) { q } else { -q })
}

pub fn evaluate(n: &Node) -> Result<i64, String> {
    match n {
        Node::Num(v) => Ok(*v),
        Node::Neg(inner) => Ok(-evaluate(inner)?),
        Node::Bin(op, l, r) => {
            let x = evaluate(l)?;
            let y = evaluate(r)?;
            match op {
                '+' => Ok(x + y),
                '-' => Ok(x - y),
                '*' => Ok(x * y),
                '/' => divide(x, y),
                '%' => Ok(x - divide(x, y)? * y),
                _ => {
                    if y < 0 {
                        return Err("negative exponent".to_string());
                    }
                    Ok(x.pow(y as u32))
                }
            }
        }
    }
}

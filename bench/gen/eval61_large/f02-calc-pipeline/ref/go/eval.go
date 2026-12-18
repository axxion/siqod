package main

func divide(x, y int) (int, error) {
	if y == 0 {
		return 0, calcError("division by zero")
	}
	return x / y, nil
}

func evaluate(n *Node) (int, error) {
	if n.Op == "num" {
		return n.Value, nil
	}
	x, err := evaluate(n.Left)
	if err != nil {
		return 0, err
	}
	if n.Op == "neg" {
		return -x, nil
	}
	y, err := evaluate(n.Right)
	if err != nil {
		return 0, err
	}
	switch n.Op {
	case "+":
		return x + y, nil
	case "-":
		return x - y, nil
	case "*":
		return x * y, nil
	case "/":
		return divide(x, y)
	case "%":
		q, err := divide(x, y)
		if err != nil {
			return 0, err
		}
		return x - q*y, nil
	}
	if y < 0 {
		return 0, calcError("negative exponent")
	}
	result := 1
	for i := 0; i < y; i++ {
		result *= x
	}
	return result, nil
}

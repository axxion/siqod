package main

import "strconv"

type Node struct {
	Op    string
	Value int
	Left  *Node
	Right *Node
}

type Parser struct {
	ts []Token
	i  int
}

func unexpected(ts []Token, i int) error {
	if i >= len(ts) {
		return calcError("unexpected end of input")
	}
	return calcError("unexpected '%s' at %d", ts[i].Text, ts[i].Pos)
}

func (p *Parser) isOp(ops string) bool {
	if p.i >= len(p.ts) || p.ts[p.i].Kind != "op" {
		return false
	}
	for _, c := range ops {
		if p.ts[p.i].Text == string(c) {
			return true
		}
	}
	return false
}

func (p *Parser) parse() (*Node, error) {
	n, err := p.expr()
	if err != nil {
		return nil, err
	}
	if p.i < len(p.ts) {
		return nil, unexpected(p.ts, p.i)
	}
	return n, nil
}

func (p *Parser) expr() (*Node, error) {
	left, err := p.term()
	if err != nil {
		return nil, err
	}
	for p.isOp("+-") {
		op := p.ts[p.i].Text
		p.i++
		right, err := p.term()
		if err != nil {
			return nil, err
		}
		left = &Node{Op: op, Left: left, Right: right}
	}
	return left, nil
}

func (p *Parser) term() (*Node, error) {
	left, err := p.unary()
	if err != nil {
		return nil, err
	}
	for p.isOp("*/%") {
		op := p.ts[p.i].Text
		p.i++
		right, err := p.unary()
		if err != nil {
			return nil, err
		}
		left = &Node{Op: op, Left: left, Right: right}
	}
	return left, nil
}

func (p *Parser) unary() (*Node, error) {
	if p.isOp("-") {
		p.i++
		inner, err := p.unary()
		if err != nil {
			return nil, err
		}
		return &Node{Op: "neg", Left: inner}, nil
	}
	return p.power()
}

func (p *Parser) power() (*Node, error) {
	base, err := p.atom()
	if err != nil {
		return nil, err
	}
	if p.isOp("^") {
		p.i++
		exp, err := p.unary()
		if err != nil {
			return nil, err
		}
		return &Node{Op: "^", Left: base, Right: exp}, nil
	}
	return base, nil
}

func (p *Parser) atom() (*Node, error) {
	if p.i >= len(p.ts) {
		return nil, unexpected(p.ts, p.i)
	}
	t := p.ts[p.i]
	if t.Kind == "num" {
		p.i++
		v, _ := strconv.Atoi(t.Text)
		return &Node{Op: "num", Value: v}, nil
	}
	if t.Kind == "open" {
		p.i++
		inner, err := p.expr()
		if err != nil {
			return nil, err
		}
		if p.i < len(p.ts) && p.ts[p.i].Kind == "close" {
			p.i++
			return inner, nil
		}
	}
	return nil, unexpected(p.ts, p.i)
}

func parse(ts []Token) (*Node, error) {
	p := &Parser{ts: ts}
	return p.parse()
}

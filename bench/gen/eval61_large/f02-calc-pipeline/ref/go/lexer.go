package main

import (
	"errors"
	"fmt"
	"strings"
)

type Token struct {
	Kind string
	Text string
	Pos  int
}

func calcError(format string, args ...any) error {
	return errors.New(fmt.Sprintf(format, args...))
}

func isDigit(c rune) bool {
	return c >= '0' && c <= '9'
}

func lex(line string) ([]Token, error) {
	s := []rune(line)
	var out []Token
	i := 0
	for i < len(s) {
		c := s[i]
		switch {
		case c == ' ' || c == '\t':
			i++
		case isDigit(c):
			j := i
			for j < len(s) && isDigit(s[j]) {
				j++
			}
			out = append(out, Token{"num", string(s[i:j]), i + 1})
			i = j
		case strings.ContainsRune("+-*/%^", c):
			out = append(out, Token{"op", string(c), i + 1})
			i++
		case c == '(':
			out = append(out, Token{"open", "(", i + 1})
			i++
		case c == ')':
			out = append(out, Token{"close", ")", i + 1})
			i++
		default:
			return nil, calcError("bad character '%s' at %d", string(c), i+1)
		}
	}
	return out, nil
}

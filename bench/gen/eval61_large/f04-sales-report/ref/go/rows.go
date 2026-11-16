package main

import (
	"strconv"
	"strings"
	"unicode/utf8"
)

type Row struct {
	Date    string
	Region  string
	Product string
	Qty     int
	Cents   int
}

func splitFields(line string) []string {
	var fields []string
	var cur []rune
	quoted := false
	s := []rune(line)
	for i := 0; i < len(s); i++ {
		c := s[i]
		if quoted {
			if c == '"' {
				if i+1 < len(s) && s[i+1] == '"' {
					cur = append(cur, '"')
					i++
				} else {
					quoted = false
				}
			} else {
				cur = append(cur, c)
			}
		} else if c == '"' {
			quoted = true
		} else if c == ',' {
			fields = append(fields, string(cur))
			cur = nil
		} else {
			cur = append(cur, c)
		}
	}
	return append(fields, string(cur))
}

func isDigits(s string) bool {
	if s == "" {
		return false
	}
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return true
}

func parseCents(s string) (int, bool) {
	parts := strings.Split(strings.TrimSpace(s), ".")
	if len(parts) > 2 || !isDigits(parts[0]) {
		return 0, false
	}
	whole, err := strconv.Atoi(parts[0])
	if err != nil {
		return 0, false
	}
	if len(parts) == 1 {
		return whole * 100, true
	}
	frac := parts[1]
	if !isDigits(frac) || len(frac) > 2 {
		return 0, false
	}
	f, _ := strconv.Atoi(frac)
	if len(frac) == 1 {
		f *= 10
	}
	return whole*100 + f, true
}

func parseRow(line string) (Row, bool) {
	f := splitFields(line)
	if len(f) != 5 {
		return Row{}, false
	}
	qtyText := strings.TrimSpace(f[3])
	cents, ok := parseCents(f[4])
	if !isDigits(qtyText) || !ok || utf8.RuneCountInString(strings.TrimSpace(f[0])) != 10 {
		return Row{}, false
	}
	qty, err := strconv.Atoi(qtyText)
	if err != nil || qty <= 0 {
		return Row{}, false
	}
	return Row{strings.TrimSpace(f[0]), strings.TrimSpace(f[1]), strings.TrimSpace(f[2]), qty, cents}, true
}

func parseRows(text string) ([]Row, int) {
	lines := strings.Split(strings.ReplaceAll(text, "\r", ""), "\n")
	var rows []Row
	skipped := 0
	for i := 1; i < len(lines); i++ {
		if strings.TrimSpace(lines[i]) != "" {
			row, ok := parseRow(lines[i])
			if ok {
				rows = append(rows, row)
			} else {
				skipped++
			}
		}
	}
	return rows, skipped
}

package accounts

import (
	"os"
	"path/filepath"
	"strings"
	"unicode/utf8"
)

// codexSkipsOpenAIAuth reports whether dir's config.toml selects a model
// provider that sets requires_openai_auth to false. Codex then runs without
// a ChatGPT login. A missing or unreadable file, or a file this can't parse,
// is not that: a guess would let a session start that Codex would refuse.
func codexSkipsOpenAIAuth(dir string) bool {
	raw, err := os.ReadFile(filepath.Join(dir, "config.toml"))
	if err != nil {
		return false
	}
	return codexConfigSkipsOpenAIAuth(string(raw))
}

func codexConfigSkipsOpenAIAuth(raw string) bool {
	cfg, ok := parseCodexConfig(raw)
	return ok && cfg.skipsOpenAIAuth()
}

// codexConfig is the slice of config.toml that decides the login above.
// It keeps no secrets: a bearer token or an API key is never stored.
type codexConfig struct {
	modelProvider   string
	profile         string
	profileProvider map[string]string
	requiresAuth    map[string]bool
}

func (c codexConfig) skipsOpenAIAuth() bool {
	provider := c.modelProvider
	if c.profile != "" {
		if p, ok := c.profileProvider[c.profile]; ok && p != "" {
			provider = p
		}
	}
	if provider == "" {
		return false
	}
	requires, ok := c.requiresAuth[provider]
	return ok && !requires
}

func (c *codexConfig) setString(path []string, value string) {
	switch {
	case len(path) == 1 && path[0] == "model_provider":
		c.modelProvider = value
	case len(path) == 1 && path[0] == "profile":
		c.profile = value
	case len(path) == 3 && path[0] == "profiles" && path[2] == "model_provider":
		c.profileProvider[path[1]] = value
	}
}

func (c *codexConfig) setBool(path []string, value bool) {
	if len(path) == 3 && path[0] == "model_providers" && path[2] == "requires_openai_auth" {
		c.requiresAuth[path[1]] = value
	}
}

type tomlParser struct {
	s     string
	i     int
	table []string
	cfg   codexConfig
}

func parseCodexConfig(raw string) (codexConfig, bool) {
	p := tomlParser{s: strings.NewReplacer("\r\n", "\n", "\r", "\n").Replace(raw)}
	p.cfg.profileProvider = map[string]string{}
	p.cfg.requiresAuth = map[string]bool{}
	if !p.parse() {
		return codexConfig{}, false
	}
	return p.cfg, true
}

func (p *tomlParser) parse() bool {
	for {
		p.skipSpaceAndComments()
		if p.eof() {
			return true
		}
		if p.peek() == '[' {
			if !p.parseTable() {
				return false
			}
			continue
		}
		if !p.parseKeyVal(p.table, true) {
			return false
		}
	}
}

func (p *tomlParser) parseTable() bool {
	if p.peek() != '[' {
		return false
	}
	p.i++
	array := p.peek() == '['
	if array {
		p.i++
	}
	path, ok := p.parseKeyPath()
	if !ok {
		return false
	}
	p.skipHorizontal()
	if p.peek() != ']' {
		return false
	}
	p.i++
	if array {
		p.skipHorizontal()
		if p.peek() != ']' {
			return false
		}
		p.i++
	}
	p.table = path
	return true
}

// parseKeyVal reads a key and its value. record is false inside an array, whose
// elements are not the login config. base is the table the key sits in.
func (p *tomlParser) parseKeyVal(base []string, record bool) bool {
	rel, ok := p.parseKeyPath()
	if !ok {
		return false
	}
	p.skipSpaceAndComments()
	if p.peek() != '=' {
		return false
	}
	p.i++
	return p.parseValue(append(append([]string{}, base...), rel...), record)
}

func (p *tomlParser) parseValue(path []string, record bool) bool {
	p.skipSpaceAndComments()
	switch p.peek() {
	case '"', '\'':
		value, ok := p.parseString()
		if !ok {
			return false
		}
		if record {
			p.cfg.setString(path, value)
		}
		return true
	case '{':
		return p.parseInline(path, record)
	case '[':
		return p.parseArray()
	default:
		word, ok := p.parseBare()
		if !ok {
			return false
		}
		if record && (word == "true" || word == "false") {
			p.cfg.setBool(path, word == "true")
		}
		return true
	}
}

func (p *tomlParser) parseInline(path []string, record bool) bool {
	if p.peek() != '{' {
		return false
	}
	p.i++
	for {
		p.skipSpaceAndComments()
		if p.peek() == '}' {
			p.i++
			return true
		}
		if p.eof() || !p.parseKeyVal(path, record) {
			return false
		}
		p.skipSpaceAndComments()
		if p.peek() == ',' {
			p.i++
			continue
		}
		if p.peek() == '}' {
			p.i++
			return true
		}
		return false
	}
}

func (p *tomlParser) parseArray() bool {
	if p.peek() != '[' {
		return false
	}
	p.i++
	for {
		p.skipSpaceAndComments()
		if p.peek() == ']' {
			p.i++
			return true
		}
		if p.eof() || !p.parseValue(nil, false) {
			return false
		}
		p.skipSpaceAndComments()
		if p.peek() == ',' {
			p.i++
			continue
		}
		if p.peek() == ']' {
			p.i++
			return true
		}
		return false
	}
}

func (p *tomlParser) parseKeyPath() ([]string, bool) {
	var parts []string
	for {
		part, ok := p.parseKey()
		if !ok {
			return nil, false
		}
		parts = append(parts, part)
		p.skipHorizontal()
		if p.peek() != '.' {
			return parts, true
		}
		p.i++
		p.skipHorizontal()
	}
}

func (p *tomlParser) parseKey() (string, bool) {
	p.skipHorizontal()
	if p.peek() == '"' || p.peek() == '\'' {
		return p.parseString()
	}
	return p.parseBareKey()
}

func (p *tomlParser) parseBareKey() (string, bool) {
	start := p.i
	for p.i < len(p.s) {
		c := p.s[p.i]
		if c >= 'A' && c <= 'Z' || c >= 'a' && c <= 'z' || c >= '0' && c <= '9' || c == '_' || c == '-' {
			p.i++
			continue
		}
		break
	}
	if p.i == start {
		return "", false
	}
	return p.s[start:p.i], true
}

func (p *tomlParser) parseString() (string, bool) {
	switch {
	case strings.HasPrefix(p.rest(), `"""`):
		return p.parseMultiline(true)
	case strings.HasPrefix(p.rest(), "'''"):
		return p.parseMultiline(false)
	case p.peek() == '"':
		return p.parseBasic()
	case p.peek() == '\'':
		return p.parseLiteral()
	default:
		return "", false
	}
}

func (p *tomlParser) parseBasic() (string, bool) {
	p.i++
	var b strings.Builder
	for p.i < len(p.s) {
		c := p.s[p.i]
		if c == '"' {
			p.i++
			return b.String(), true
		}
		if c == '\n' {
			return "", false
		}
		if c == '\\' {
			esc, ok := p.parseEscape()
			if !ok {
				return "", false
			}
			b.WriteString(esc)
			continue
		}
		b.WriteByte(c)
		p.i++
	}
	return "", false
}

func (p *tomlParser) parseLiteral() (string, bool) {
	p.i++
	start := p.i
	for p.i < len(p.s) {
		if p.s[p.i] == '\'' {
			s := p.s[start:p.i]
			p.i++
			return s, true
		}
		if p.s[p.i] == '\n' {
			return "", false
		}
		p.i++
	}
	return "", false
}

func (p *tomlParser) parseMultiline(basic bool) (string, bool) {
	p.i += 3
	if p.peek() == '\n' {
		p.i++
	}
	end := `"""`
	if !basic {
		end = "'''"
	}
	var b strings.Builder
	for p.i < len(p.s) {
		if strings.HasPrefix(p.rest(), end) {
			p.i += 3
			return b.String(), true
		}
		if basic && p.s[p.i] == '\\' {
			if p.i+1 < len(p.s) && p.s[p.i+1] == '\n' {
				p.i += 2
				for p.i < len(p.s) && (p.s[p.i] == ' ' || p.s[p.i] == '\t' || p.s[p.i] == '\n') {
					p.i++
				}
				continue
			}
			esc, ok := p.parseEscape()
			if !ok {
				return "", false
			}
			b.WriteString(esc)
			continue
		}
		b.WriteByte(p.s[p.i])
		p.i++
	}
	return "", false
}

func (p *tomlParser) parseEscape() (string, bool) {
	if p.peek() != '\\' {
		return "", false
	}
	p.i++
	if p.eof() {
		return "", false
	}
	c := p.s[p.i]
	p.i++
	switch c {
	case 'b':
		return "\b", true
	case 't':
		return "\t", true
	case 'n':
		return "\n", true
	case 'f':
		return "\f", true
	case 'r':
		return "\r", true
	case '"', '\\':
		return string(c), true
	case 'u':
		return p.parseHex(4)
	case 'U':
		return p.parseHex(8)
	default:
		return "", false
	}
}

func (p *tomlParser) parseHex(n int) (string, bool) {
	if p.i+n > len(p.s) {
		return "", false
	}
	v := rune(0)
	for range n {
		c := p.s[p.i]
		p.i++
		v <<= 4
		switch {
		case c >= '0' && c <= '9':
			v += rune(c - '0')
		case c >= 'a' && c <= 'f':
			v += rune(c-'a') + 10
		case c >= 'A' && c <= 'F':
			v += rune(c-'A') + 10
		default:
			return "", false
		}
	}
	if !utf8.ValidRune(v) {
		v = utf8.RuneError
	}
	return string(v), true
}

func (p *tomlParser) parseBare() (string, bool) {
	start := p.i
	for p.i < len(p.s) {
		c := p.s[p.i]
		if c == ' ' || c == '\t' || c == '\n' || c == '#' || c == ',' || c == '}' || c == ']' {
			break
		}
		p.i++
	}
	if p.i == start {
		return "", false
	}
	return p.s[start:p.i], true
}

func (p *tomlParser) skipSpaceAndComments() {
	for p.i < len(p.s) {
		switch p.s[p.i] {
		case ' ', '\t', '\n':
			p.i++
		case '#':
			for p.i < len(p.s) && p.s[p.i] != '\n' {
				p.i++
			}
		default:
			return
		}
	}
}

func (p *tomlParser) skipHorizontal() {
	for p.i < len(p.s) && (p.s[p.i] == ' ' || p.s[p.i] == '\t') {
		p.i++
	}
}

func (p *tomlParser) peek() byte {
	if p.eof() {
		return 0
	}
	return p.s[p.i]
}

func (p *tomlParser) eof() bool { return p.i >= len(p.s) }

func (p *tomlParser) rest() string { return p.s[p.i:] }

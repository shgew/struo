_GO_IMPORT_READER = r'''
// Adapted from Go 1.27.3 cmd/go/internal/imports/read.go and build.go.
// Copyright 2009, 2012, 2018 The Go Authors. All rights reserved.
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
// * Redistributions of source code must retain the above copyright notice,
//   this list of conditions and the following disclaimer.
// * Redistributions in binary form must reproduce the above copyright notice,
//   this list of conditions and the following disclaimer in the documentation
//   and/or other materials provided with the distribution.
// * Neither the name of Google LLC nor the names of its contributors may be
//   used to endorse or promote products derived from this software without
//   specific prior written permission.
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.

type importReader struct {
    b *bufio.Reader
    buf []byte
    peek byte
    err error
    eof bool
    nerr int
}

var errSyntax = errors.New("syntax error")
var errImportLimit = errors.New("Go source exceeds the import count limit")

func newImportReader(b *bufio.Reader) *importReader {
    if leading, err := b.Peek(3); err == nil && bytes.Equal(leading, []byte{0xef, 0xbb, 0xbf}) { b.Discard(3) }
    return &importReader{b: b}
}

func isIdent(c byte) bool {
    return 'A' <= c && c <= 'Z' || 'a' <= c && c <= 'z' || '0' <= c && c <= '9' || c == '_' || c >= utf8.RuneSelf
}

func (r *importReader) syntaxError() {
    if r.err == nil { r.err = errSyntax }
}

func (r *importReader) readByte() byte {
    c, err := r.b.ReadByte()
    if err == nil {
        r.buf = append(r.buf, c)
        if c == 0 { err = errors.New("unexpected NUL in input") }
    }
    if err != nil {
        if err == io.EOF { r.eof = true } else if r.err == nil { r.err = err }
        c = 0
    }
    return c
}

func (r *importReader) peekByte(skipSpace bool) byte {
    if r.err != nil {
        r.nerr++
        if r.nerr > 10000 { panic("Go import reader looping") }
        return 0
    }
    c := r.peek
    if c == 0 { c = r.readByte() }
    for r.err == nil && !r.eof {
        if skipSpace {
            switch c {
            case ' ', '\f', '\t', '\r', '\n', ';':
                c = r.readByte()
                continue
            case '/':
                c = r.readByte()
                if c == '/' {
                    for c != '\n' && r.err == nil && !r.eof { c = r.readByte() }
                } else if c == '*' {
                    var c1 byte
                    for (c != '*' || c1 != '/') && r.err == nil {
                        if r.eof { r.syntaxError() }
                        c, c1 = c1, r.readByte()
                    }
                } else { r.syntaxError() }
                c = r.readByte()
                continue
            }
        }
        break
    }
    r.peek = c
    return c
}

func (r *importReader) nextByte(skipSpace bool) byte {
    c := r.peekByte(skipSpace)
    r.peek = 0
    return c
}

func (r *importReader) readKeyword(kw string) {
    r.peekByte(true)
    for i := 0; i < len(kw); i++ {
        if r.nextByte(false) != kw[i] { r.syntaxError(); return }
    }
    if isIdent(r.peekByte(false)) { r.syntaxError() }
}

func (r *importReader) readIdent() {
    if !isIdent(r.peekByte(true)) { r.syntaxError(); return }
    for isIdent(r.peekByte(false)) { r.peek = 0 }
}

func (r *importReader) saveImport(save *[]string, start int) {
    if save == nil { return }
    if len(*save) >= 10000 { r.err = errImportLimit; return }
    *save = append(*save, string(r.buf[start:]))
}

func (r *importReader) readString(save *[]string) {
    switch r.nextByte(true) {
    case '`':
        start := len(r.buf) - 1
        for r.err == nil {
            if r.nextByte(false) == '`' { r.saveImport(save, start); break }
            if r.eof { r.syntaxError() }
        }
    case '"':
        start := len(r.buf) - 1
        for r.err == nil {
            c := r.nextByte(false)
            if c == '"' { r.saveImport(save, start); break }
            if r.eof || c == '\n' { r.syntaxError() }
            if c == '\\' { r.nextByte(false) }
        }
    default:
        r.syntaxError()
    }
}

func (r *importReader) readImport(imports *[]string) {
    c := r.peekByte(true)
    if c == '.' { r.peek = 0 } else if isIdent(c) { r.readIdent() }
    r.readString(imports)
}

func readImports(f io.Reader, imports *[]string) ([]byte, error) {
    r := newImportReader(bufio.NewReader(f))
    r.readKeyword("package")
    r.readIdent()
    for r.peekByte(true) == 'i' {
        r.readKeyword("import")
        if r.peekByte(true) == '(' {
            r.nextByte(false)
            for r.peekByte(true) != ')' && r.err == nil { r.readImport(imports) }
            r.nextByte(false)
        } else { r.readImport(imports) }
    }
    if r.err == nil && !r.eof { return r.buf[:len(r.buf)-1], nil }
    if r.err == errSyntax {
        r.err = nil
        for r.err == nil && !r.eof { r.readByte() }
    }
    return r.buf, r.err
}

func fileHeader(content []byte) ([]byte, []byte, bool) {
    end := 0
    p := content
    ended, inBlock := false, false
    var modern []byte
Lines:
    for len(p) > 0 {
        line := p
        if i := bytes.IndexByte(line, '\n'); i >= 0 { line, p = line[:i], p[i+1:] } else { p = p[len(p):] }
        line = bytes.TrimSpace(line)
        if len(line) == 0 && !ended { end = len(content) - len(p); continue }
        if !bytes.HasPrefix(line, []byte("//")) { ended = true }
        if !inBlock && bytes.HasPrefix(line, []byte("//go:build")) {
            rest := line[len("//go:build"):]
            if len(rest) == 0 || len(bytes.TrimSpace(rest)) < len(rest) {
                if modern != nil { return nil, nil, false }
                modern = line
            }
        }
        for len(line) > 0 {
            if inBlock {
                if i := bytes.Index(line, []byte("*/")); i >= 0 {
                    inBlock = false
                    line = bytes.TrimSpace(line[i+2:])
                    continue
                }
                continue Lines
            }
            if bytes.HasPrefix(line, []byte("//")) { continue Lines }
            if bytes.HasPrefix(line, []byte("/*")) { inBlock = true; line = bytes.TrimSpace(line[2:]); continue }
            break Lines
        }
    }
    return content[:end], modern, true
}
'''

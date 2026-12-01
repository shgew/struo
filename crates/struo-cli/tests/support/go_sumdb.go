package main

import (
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/base64"
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

func main() {
	data, err := os.ReadFile(os.Args[2])
	if err != nil {
		panic(err)
	}
	records := map[string]string{}
	for _, line := range strings.Split(strings.TrimSpace(string(data)), "\n") {
		fields := strings.Fields(line)
		key := fields[0] + "@" + strings.TrimSuffix(fields[1], "/go.mod")
		records[key] += line + "\n"
	}
	keys := make([]string, 0, len(records))
	for key := range records {
		keys = append(keys, key)
	}
	sort.Strings(keys)
	if len(keys) != 2 {
		panic("fixture needs exactly two module records")
	}
	left := sha256.Sum256(append([]byte{0}, []byte(records[keys[0]])...))
	right := sha256.Sum256(append([]byte{0}, []byte(records[keys[1]])...))
	tile := append(left[:], right[:]...)
	root := sha256.Sum256(append([]byte{1}, tile...))
	seed := sha256.Sum256([]byte("Struo sumdb test key, never a production trust key" + os.Args[3]))
	private := ed25519.NewKeyFromSeed(seed[:])
	public := append([]byte{1}, private.Public().(ed25519.PublicKey)...)
	name := "sum.fixture.test"
	keyHash := sha256.Sum256(append([]byte(name+"\n"), public...))
	text := fmt.Sprintf("go.sum database tree\n2\n%s\n", base64.StdEncoding.EncodeToString(root[:]))
	signature := append(keyHash[:4], ed25519.Sign(private, []byte(text))...)
	note := text + "\n— " + name + " " + base64.StdEncoding.EncodeToString(signature) + "\n"
	base := filepath.Join(os.Args[1], "sumdb", name)
	write := func(path string, data []byte) {
		path = filepath.Join(base, path)
		if err := os.MkdirAll(filepath.Dir(path), 0755); err != nil {
			panic(err)
		}
		if err := os.WriteFile(path, data, 0644); err != nil {
			panic(err)
		}
	}
	write("supported", nil)
	write("latest", []byte(note))
	write("tile/8/0/000.p/2", tile)
	for id, key := range keys {
		write("lookup/"+key, []byte(fmt.Sprintf("%d\n%s\n%s", id, records[key], note)))
	}
	fmt.Printf("%s+%x+%s", name, keyHash[:4], base64.StdEncoding.EncodeToString(public))
}

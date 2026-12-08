# Vyom Language Server Protocol (LSP)

Vyom includes a built-in, zero-dependency Rust Language Server Protocol implementation (`vyom lsp`) providing IDE diagnostics, completions, hover documentation, and semantic tokens.

## Features

- **Text Synchronization**: `didOpen`, `didChange`, `didSave`, `didClose`
- **Auto-completion**: Keywords, types, built-in functions, and document-local functions/variables
- **Hover Information**: Markdown documentation for keywords, built-ins, types, and user-defined function/variable signatures
- **Error Diagnostics**: Real-time lexing, parsing, and static type-checking diagnostics
- **Semantic Tokens**: Delta-encoded semantic tokens for syntax highlighting

## Building

```bash
cargo build --release
```

The binary is built at `target/release/vyom`.

## Usage

### Command Line

```bash
./target/release/vyom lsp
```

### Editor Configuration

#### Visual Studio Code

Add to your `settings.json`:

```json
{
  "languageserver": {
    "vyom": {
      "command": "vyom",
      "args": ["lsp"],
      "filetypes": ["vyom"],
      "rootPatterns": [".git", "Cargo.toml"]
    }
  }
}
```

#### Neovim (with `nvim-lspconfig`)

```lua
require'lspconfig'.vyom_lsp.setup{
  cmd = {'vyom', 'lsp'},
  filetypes = {'vyom'},
  root_dir = lspconfig.util.root_pattern('.git', 'Cargo.toml'),
}
```

#### Vim (with `coc.nvim`)

```json
{
  "client": {
    "vyom-lsp": {
      "command": ["vyom", "lsp"],
      "filetypes": ["vyom"],
      "root": "."
    }
  }
}
```

#### Emacs (with `lsp-mode`)

```elisp
(lsp-register-client
  (make-lsp-client :new-connection (lsp-stdio-connection '("vyom" "lsp"))
                   :major-modes '(vyom-mode)
                   :server-id 'vyom-lsp))
```

## Supported Completions & Hover

- **Keywords**: `fn`, `function`, `give`, `when`, `else`, `while`, `for`, `loop`, `break`, `match`, `case`, `guard`, `is`, `class`, `extends`, `implements`, `interface`, `abstract`, `static`, `public`, `private`, `protected`, `new`, `this`, `super`, `const`, `var`, `set`, `show`, `try`, `catch`, `throw`, `true`, `false`, `null`
- **Types**: `int`, `float`, `number`, `string`, `str`, `bool`, `boolean`, `list`, `tuple`, `dict`, `set`, `array`, `any`, `object`
- **Built-in Functions**: `show`, `toString`, `len`, `typeOf`, `assert`, `readFile`, `writeFile`, `globMatch`, `matchPattern`, `regexMatch`, `regexSearch`, `regexFindAll`, `regexMatchDict`, `Promise`

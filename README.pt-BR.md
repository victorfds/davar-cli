<p align="left">
  <img src="docs/davar-logo.svg" alt="Davar" width="640">
</p>

`Davar` (`דבר`, palavra) e um leitor de Tanakh para terminal. O binario e `davar-cli`.

Este README em portugues e secundario. A documentacao oficial do projeto fica em [README.md](README.md).

## Screenshots

As imagens usam GNU FreeMono, a fonte utilizada nas capturas do terminal.

| Comando | Tela |
| --- | --- |
| `davar-cli show --mode random` | ![Versiculo aleatorio](docs/screenshots/show-random.png) |
| Leitor interativo | ![Leitor interativo](docs/screenshots/reader.png) |
| Popup de traducoes | ![Popup de traducoes](docs/screenshots/translation-switch.png) |
| Busca interativa | ![Busca por Joshua 1:9](docs/screenshots/search.png) |
| Selecao de traducoes | ![Selecao de traducoes](docs/screenshots/translation-selection.png) |
| Progresso de download | ![Progresso de download](docs/screenshots/download-progress.png) |
| `davar-cli config show` | ![Configuracao](docs/screenshots/config-show.png) |

## Uso Rapido

Clone o projeto, entre na pasta do codigo fonte e instale o binario final globalmente:

```bash
git clone https://github.com/victorfds/davar-cli.git davar-cli
cd davar-cli
cargo install --path . --locked
```

Depois da instalacao, execute `davar-cli` de qualquer diretorio.

Na primeira execucao, rode o comando sem argumentos. O setup guiado permite escolher o escopo e as traducoes, e essas escolhas ficam salvas para os proximos usos.

```bash
davar-cli
```

Use comandos de leitura:

```bash
davar-cli
davar-cli show Genesis 1:1
davar-cli show --mode random
davar-cli show --mode sequential
davar-cli show --mode weekly
davar-cli --help
davar-cli show --help
davar-cli config show
davar-cli config translations
davar-cli config set-translation --mode random --translation "the-holy-scriptures-a-new-translation-jps-1917"
davar-cli config clear-translation --mode random
davar-cli config choose-translations
```

Para ter sempre a palavra visivel ao abrir o terminal, adicione um versiculo aleatorio na inicializacao do shell:

```bash
if command -v davar-cli >/dev/null 2>&1; then
  davar-cli show --mode random
fi
```

No Zsh, isso geralmente fica em `~/.zshrc`; no Bash, geralmente fica em `~/.bashrc`.

## Traducoes

Liste traducoes retornadas pela Sefaria:

```bash
davar-cli setup --scope torah --list
```

Instale uma traducao especifica:

```bash
davar-cli setup \
  --scope torah \
  --translation "The Holy Scriptures: A New Translation (JPS 1917)"
```

No leitor interativo, pressione `t` para trocar, instalar ou remover traducoes. O popup mostra a cobertura da traducao instalada, por exemplo `[english; 6/39 books; partial]` ou `[english; 39/39 books; complete]`.

Para saber quais valores usar nas traducoes por modo, liste as traducoes instaladas:

```bash
davar-cli config translations
```

O valor recomendado e o `slug` exibido na listagem. Cada modo nao interativo pode usar uma traducao diferente:

```bash
davar-cli config set-translation --mode random --translation "the-holy-scriptures-a-new-translation-jps-1917"
davar-cli config set-translation --mode sequential --translation "sefaria-community-translation"
davar-cli config set-translation --mode weekly --translation "publicado-em-5784-saymon-pires-da-silva-pt"
```

Tambem e possivel configurar os tres modos em uma sequencia interativa:

```bash
davar-cli config choose-translations
```

Referencias explicitas, como `davar-cli show Genesis 1:1`, continuam usando a traducao ativa do leitor.

A busca interativa usa [`rg`](https://github.com/BurntSushi/ripgrep) quando disponivel.

Ao fechar o leitor, o Davar salva o versiculo ativo e volta para ele na proxima execucao de `davar-cli` sem referencia.

## Atalhos Principais

- `j` ou seta para baixo: proximo versiculo.
- `k` ou seta para cima: versiculo anterior.
- `Ctrl-d`: meia pagina para baixo.
- `Ctrl-u`: meia pagina para cima.
- `Ctrl-f`: busca.
- `t`: traducoes.
- `v`: opcoes de exibicao.
- `q`: sair.

## Desenvolvimento

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```

Os textos e metadados vem da Sefaria. Veja [data/ATTRIBUTION.md](data/ATTRIBUTION.md).

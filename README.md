<p align="center">
  <img src="assets/tasks.svg" width="96" alt="Ícone do Tasks">
</p>

<h1 align="center">Tasks</h1>

<p align="center">
  Uma lista de tarefas em cards, feita para ter pouca coisa na tela.<br>
  Rust + egui. Um binário, ~20 MB de memória própria, CPU em zero quando parado.
</p>

<p align="center">
  <img src="docs/light.png" width="420" alt="Tasks no modo claro">
  &nbsp;
  <img src="docs/dark.png" width="420" alt="Tasks no modo escuro">
</p>

## O que faz

- **Cards** com título e descrição. Cada card pode ter sub-tasks.
- **Concluir:** clica no círculo. O check aparece, o card espera 0,8 s e vai para **Concluídas**, que fica fechada.
- **Editar:** clica no texto do card.
- **Botão direito:** concluir, editar, adicionar sub-task, mover para dentro de outro card, tornar card principal, excluir.
- **Arrastar:** solta na borda de um card para reordenar. Solta no meio para virar sub-task dele.
- **Desfazer:** apagou sem querer? Clica em *Desfazer* no aviso, ou aperta Ctrl+Z.
- **Modo claro e escuro**, com o botão no canto. A escolha fica salva.

<p align="center">
  <img src="docs/drag-nest.png" width="420" alt="Arrastando um card para dentro de outro">
  &nbsp;
  <img src="docs/menu.png" width="420" alt="Menu de botão direito com o submenu Mover">
</p>

## Atalhos

| Tecla | Ação |
|---|---|
| `N` | Nova task |
| `Enter` | Cria a task, ou fecha a edição |
| `Tab` | Vai do título para a descrição |
| `Ctrl+Enter` | Cria a task estando na descrição |
| `Esc` | Cancela: o rascunho, a edição ou o arrasto |
| `Ctrl+Z` | Desfaz a última exclusão |

## Instalar (Linux)

Precisa do [Rust](https://rustup.rs). Depois:

```bash
git clone https://github.com/G59-Toneli/tasks.git
cd tasks
./install.sh
```

O script compila em modo release e instala:

- o binário em `~/.local/bin/tasks`;
- o ícone em `~/.local/share/icons`;
- o atalho do menu em `~/.local/share/applications/tasks.desktop`.

Os dados ficam em `~/.local/share/tasks/tasks.json`. A gravação é atômica: um arquivo temporário e depois um rename. Se o arquivo estiver corrompido, ele é movido para o lado e nunca é sobrescrito.

## Design

O visual segue a paleta da Apple em preto e branco. Os tamanhos não foram escolhidos a olho: cada um sai de uma regra, e as regras estão em [`src/theme.rs`](src/theme.rs).

- **Grid de 4 pt.** Todo espaçamento é múltiplo de 4.
- **Raio concêntrico.** Raio de dentro = raio de fora − padding. O card tem raio 18 e padding 12, então o sub-card tem raio 6. O menu tem raio 10, que é o raio 6 dos itens mais o padding 4.
- **Altura de controle** = altura da linha + 2 × padding vertical, ou seja, 20 + 2 × 4 = 28.
- **Tipografia:** [Inter](https://rsms.me/inter/), a fonte aberta mais próxima da SF Pro. Título grande com tamanho 28 e tracking −0,6. O círculo do checkbox tem ≈ 1,3 × o tamanho da fonte.
- **Cor:** a paleta clara parte de `#FFFFFF`, `#F5F5F7` e `#1D1D1F`. A escura espelha essas três. Não existe cor de acento.
- **Uma única sombra,** e só no que flutua: o menu e o card sendo arrastado.

## Por dentro

| Arquivo | O que tem |
|---|---|
| `src/main.rs` | Interface: composer, cards, menu, arrastar e soltar, toast |
| `src/store.rs` | Dados: tarefas, ordem manual, regras de aninhamento, gravação atômica, testes |
| `src/theme.rs` | Design tokens e paletas |
| `src/script.rs` | Roteiro de input para testes, só no build de desenvolvimento |

Rodar os testes:

```bash
cargo test
```

Testar a interface sem mexer no mouse: o build com a feature `shot` aceita um roteiro de cliques e teclas e salva um PNG no fim.

```bash
cargo build --features shot
TASKS_DATA=/tmp/t.json TASKS_SCRIPT="click 200 112; text Comprar pão; key Enter" \
  TASKS_SHOT=/tmp/t.png ./target/debug/tasks
```

O build normal (`cargo build --release`) não inclui nada disso.

## Licença

Código sob [MIT](LICENSE). A fonte Inter vai embutida sob a [SIL Open Font License](assets/fonts/Inter-LICENSE.txt).

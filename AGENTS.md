# Regras de operação para agentes — Mistura Tintas

## Ordem obrigatória de leitura
Antes de escrever ou alterar código, leia nesta ordem:
1. `docs/SPEC.md`
2. `docs/FLOWS.md`
3. `docs/DESIGN.md`
4. `docs/TASKS.md`

## Tecnologias e comandos
- **Core / Full-stack:** Rust + Axum + Topcoat + Tokio
- **UI / Estilo:** Tailwind CSS + Iconify + Fontsource (integrados no build, sem depender de CDN em runtime)
- **Banco de Dados:** SQLite + SQLx (modo WAL; schema portável para PostgreSQL caso escale para múltiplos servidores)
- **Auth / Sessão:** Sessões nativas do Topcoat + `argon2`
- **Middlewares / Logs:** `tower-http` + `tracing`
- **Motor de cores / imagem:** Extração de paleta e quantização em Rust (`image` + espaço CIELAB / k-means) + mistura física de pigmentos baseada em Kubelka-Munk (calculada no servidor em Rust e espelhada no prato interativo)
- **Rodar local:** `cargo run`
- **Build:** `cargo build --release`
- **Testes:** `cargo test`
- **Lint/Tipos:** `cargo clippy --all-targets`

## Ciclo de trabalho
1. Escolha a próxima tarefa pendente em `docs/TASKS.md`.
2. Implemente apenas o escopo da tarefa atual, sem refatorações fora da fila.
3. Garanta os 4 estados de interface em toda tela/componente: **normal**, **carregando**, **vazio** e **erro**.
4. Ao criar ou atualizar diagramas de arquitetura, fluxos, estados ou banco de dados, use a skill `diagram-design` e salve em `docs/diagrams/` (referenciando em `docs/FLOWS.md`).
5. Execute `cargo check`, `cargo clippy --all-targets` e `cargo test`. Corrija todas as falhas antes de avançar.
6. Atualize o status em `docs/TASKS.md` apenas quando todas as verificações passarem.

## Quando parar e perguntar ao usuário
- Requisito ambíguo ou conflito com `docs/SPEC.md`.
- Mudança destrutiva em banco de dados, migrations já aplicadas ou arquivos de catálogo.
- Ações externas irreversíveis (deploy em produção, publicação pública, envio de e-mails ou pagamentos).
- Nova funcionalidade fora da lista de escopo da fase atual.

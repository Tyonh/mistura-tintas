# Fila de Tarefas — Mistura Tintas

Use `[ ]` para pendente, `[-]` para em andamento e `[x]` para concluída (somente após verificação).

## Fase 1: Base do projeto e autenticação
- [x] **T-01: Setup inicial da stack Rust + Axum + Topcoat + SQLite/SQLx**
  - **Escopo:** Inicializar projeto Cargo com Axum, Topcoat, Tokio, SQLx (SQLite WAL), `tower-http`, `tracing`, `argon2` e pipeline integrado de Tailwind CSS + Iconify + Fontsource. Criar rota `/health` e layout base respeitando os tokens de `docs/DESIGN.md`.
  - **Critério de aceite:** `cargo check`, `cargo clippy --all-targets`, `cargo test` passam e o servidor sobe respondendo `200 OK` em `/health` e `/`.

- [x] **T-02: Contas de usuário, sessões e proteção de rotas**
  - **Escopo:** Criar migrations de `users` e sessões Topcoat, telas de cadastro e login (estados normal, carregando, erro de validação/credenciais) e middleware protegendo `/bancada` e `/projetos`.
  - **Critério de aceite:** Testes automatizados cobrindo cadastro, login, rejeição de senha inválida, acesso bloqueado sem sessão e logout.

## Fase 2: Catálogo Acrilex e Minha Bancada
- [x] **T-03: Catálogo oficial Acrilex Acrílica Fosca (seed)**
  - **Escopo:** Criar tabela `paints` e seed idempotente com a cartela oficial da **Acrilex Acrílica Fosca** (código, nome, família, hex de referência e força de tingimento padrão por família/pigmento).
  - **Critério de aceite:** Migration + seed rodam de forma idempotente e teste confirma carga completa sem duplicatas.

- [x] **T-04: Tela "Minha Bancada" (inventário pessoal de tintas)**
  - **Escopo:** Criar tabela `user_paints` e tela responsiva para marcar/desmarcar potes disponíveis, buscar por nome/código, filtrar por família e ajustar a força de tingimento opcional (`fraca` / `padrão` / `forte`). Contemplar estados normal, carregando, vazio (busca sem resultado ou nenhuma tinta marcada) e erro.
  - **Critério de aceite:** Marcar/desmarcar e ajustar força persistem no SQLite e testes de integração validam isolamento entre usuários diferentes.

## Fase 3: Motor de cores, upload e receitas
- [x] **T-05: Motor de mistura física (Kubelka-Munk) e conversor de gotas/porcentagens**
  - **Escopo:** Implementar módulo Rust puro para simular mistura física de pigmentos (Kubelka-Munk em espectro simplificado), calcular distância perceptual (CIELAB Delta-E / % de fidelidade), otimizar combinações de até 3-4 tintas restritas ao inventário do usuário, converter para gotas inteiras (`10`, `20` ou `40` gotas) + porcentagens fechando 100%, e sugerir qual família falta quando a fidelidade for baixa.
  - **Critério de aceite:** Testes unitários verificam que azul + amarelo gera verde (não cinza), que receitas usam apenas tintas do inventário, que gotas são inteiras e porcentagens somam 100%.

- [x] **T-06: Projetos e upload de imagem de referência (pintura ou miniatura)**
  - **Escopo:** Criar tabelas `projects` e `project_colors`, fluxo de criação de projeto (nome, tipo `pintura`/`miniatura`, upload seguro de JPG/PNG/WebP até 10 MB com redimensionamento) e extração automática de 4 a 8 cores essenciais dominantes em CIELAB. Contemplar todos os estados de tela.
  - **Critério de aceite:** Upload válido cria projeto e salva cores extraídas; arquivos inválidos ou acima do limite retornam erro amigável sem salvar lixo em disco.

## Fase 4: Conta-gotas, receitas na tela e prato interativo
- [x] **T-07: Tela do Projeto com conta-gotas e lista de receitas**
  - **Escopo:** Exibir a imagem do projeto com marcadores clicáveis das cores essenciais, ferramenta de conta-gotas para pescar novas cores na imagem (ideal para detalhes de miniaturas), renomear/remover cores e listar automaticamente a receita em gotas + porcentagem + comparação `Alvo vs Mistura` + alerta de tinta faltante.
  - **Critério de aceite:** Adicionar cor via conta-gotas gera e salva a receita correspondente; recarregar a página mantém todo o caderno do projeto.

- [x] **T-08: Prato interativo de mistura e ajuste fino de gotas**
  - **Escopo:** Implementar componente interativo no cartão da cor para adicionar/remover gotas (`+1` / `-1`), alternar volume total (`10 / 20 / 40` gotas), atualizar a prévia da cor misturada e porcentagens ao vivo e salvar a receita customizada no projeto.
  - **Critério de aceite:** Alterações no prato recalculam cor e porcentagens sem recarregar a página, persistem ao clicar em Salvar e testes de ponta a ponta validam o fluxo completo.

# Especificação do Projeto (SDD) — Mistura Tintas

## Objetivo
Aplicativo web responsivo (focado em celular na bancada e desktop) que ajuda artistas, artesãos e pintores de miniaturas a descobrirem **como misturar suas próprias tintas Acrilex** para atingir as cores essenciais de qualquer imagem de referência (pintura, ilustração ou modelo/boneco de miniatura), entregando receitas práticas em **gotas e porcentagens**.

## Usuários e perfis
- **Pintor / Modelista (usuário autenticado):** cria sua conta, marca quais potes da cartela Acrilex possui na bancada, cria projetos a partir de fotos de pinturas ou miniaturas, escolhe ou extrai as cores essenciais, consulta receitas em gotas + porcentagem e salva um caderno de receitas por projeto.
- **Visitante (não autenticado):** pode acessar apenas telas de login e cadastro (e uma visualização demonstrativa somente leitura opcional no futuro; na Fase 1 redireciona para login).

## Requisitos funcionais (o que entra)
- **RF-01 — Contas e sessões:** Cadastro com e-mail e senha (hash `argon2`), login, logout e proteção de rotas privadas com sessões nativas do Topcoat.
- **RF-02 — Catálogo oficial Acrilex Acrílica Fosca:** Base pré-carregada com nomes, códigos oficiais, família de cor, hex de referência e força de tingimento padrão (sem exigir calibração prévia do usuário).
- **RF-03 — Inventário pessoal de tintas ("Minha Bancada"):** Cada usuário marca/desmarca quais cores base possui, busca por nome ou código, filtra por família e pode aplicar um ajuste fino opcional de força de tingimento (`mais fraca` / `padrão` / `mais forte`) por pote, caso note diferença na prática.
- **RF-04 — Projetos com foto de referência (pintura ou miniatura):** Usuário cria um projeto com nome, categoria (`Pintura` ou `Miniatura / Boneco`) e faz upload de uma imagem (JPG, PNG ou WebP até 10 MB).
- **RF-05 — Extração automática e conta-gotas de cores essenciais:**
  - Extrai automaticamente de 4 a 8 cores essenciais dominantes da imagem (ignorando ruído de fundo quando possível).
  - Permite tocar/clicar em qualquer ponto da imagem (conta-gotas com zoom) para adicionar uma cor específica (ex.: tom de pele, armadura, capa ou sombra de uma miniatura).
  - Permite remover ou renomear cada cor essencial do projeto (ex.: "Capa vermelha", "Armadura sombra").
- **RF-06 — Motor de receita de mistura subtrativa (Beer-Lambert 10 bandas + CIEDE2000) restrito ao inventário:**
  - Calcula a melhor mistura usando **exclusivamente as tintas marcadas no inventário do usuário** (limitando cada receita a no máximo 3 ou 4 tintas para ser prática na bancada).
  - Exibe a receita em **gotas inteiras** (com seletor de tamanho do lote: ex. `10`, `20` ou `40` gotas) **e em porcentagem (%)** de cada tinta.
  - Mostra lado a lado **Cor Alvo vs. Cor da Mistura** e um indicador claro de fidelidade (porcentagem de proximidade baseada em Delta-E CIELAB).
  - Quando a fidelidade ficar baixa (ex.: abaixo de 80%), sinaliza qual família de tinta base está faltando na bancada (ex.: "Falta um azul escuro ou branco para chegar mais perto").
- **RF-07 — Prato interativo de mistura:** Área visual inspirada em paleta de ateliê onde o usuário pode testar pequenas variações (`+1 gota` / `-1 gota`) na receita sugerida e ver em tempo real o tom resultante e as novas porcentagens antes de salvar.
- **RF-08 — Caderno do projeto:** Salva todas as cores essenciais e receitas escolhidas dentro do projeto para consulta rápida enquanto pinta.
- **RF-09 — Biblioteca de Paletas & Misturas Salvas (`/paletas`):** Permite salvar a paleta completa de um projeto ou uma mistura individual (mantendo a receita exata ajustada no prato) e aplicá-las em outros projetos da mesma conta.

## Fora de escopo (o que NÃO entra agora)
- Calibração obrigatória por câmera/espectrofotômetro antes de usar o app.
- Catálogos de tintas importadas (Vallejo, Citadel, Liquitex) ou outras marcas brasileiras na Fase 1 (o modelo de dados já suporta `brand` e `line`, mas a carga inicial é focada em **Acrilex Acrílica Fosca**).
- Remoção automática de fundo por IA pesada (modelos de visão em GPU).
- Compartilhamento público social de projetos, comentários ou loja integrada.
- Aplicativo nativo iOS/Android compilado separado (a interface web responsiva atende celular e desktop).

## Regras de negócio e limites
- **Isolamento por conta:** Um usuário só enxerga e edita seu próprio inventário, seus projetos e suas receitas.
- **Inventário mínimo:** Para calcular receitas, o usuário precisa ter pelo menos 2 tintas marcadas na bancada (idealmente incluir Branco e Preto). Caso tenha menos, a tela orienta diretamente para "Minha Bancada".
- **Upload de imagem:** Aceitar apenas `image/jpeg`, `image/png` e `image/webp` até `10 MB`; redimensionar internamente para análise rápida (ex.: lado máximo `800px`) preservando proporção.
- **Praticidade na receita:** Gotas são sempre números inteiros positivos e a soma das porcentagens fecha 100% (arredondamento consistente).
- **Segurança:** Senhas nunca armazenadas em texto puro (`argon2id`), cookies de sessão `HttpOnly` e `SameSite=Lax`, validação de MIME real no upload.

## Critérios globais de aceite
- Usuário cria conta, faz login, marca suas tintas Acrilex na bancada e o estado persiste após recarregar.
- Usuário sobe uma foto de pintura ou miniatura, recebe as cores essenciais e consegue adicionar uma cor extra pelo conta-gotas.
- Para cada cor essencial, o sistema gera uma receita válida usando apenas as tintas do usuário, exibindo **gotas + porcentagem (%) + cor alvo vs. resultado + fidelidade**.
- Ajustar gotas no prato interativo recalcula a cor e as porcentagens imediatamente e permite salvar no projeto.
- `cargo check`, `cargo clippy --all-targets` e `cargo test` passam sem erros.

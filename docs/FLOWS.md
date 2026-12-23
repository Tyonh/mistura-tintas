# Fluxos e Diagramação — Mistura Tintas

Os diagramas visuais deste projeto foram estruturados com a skill **`diagram-design`** (arquivos HTML/SVG autocontidos em `docs/diagrams/`, seguindo os tokens editoriais de `docs/DESIGN.md` — papel `#f7f5f0`, grafite `#1f2430`, ardósia `#525c6e` e terracota `#b84a27`).

## Índice de diagramas (`docs/diagrams/`)

| Diagrama | Tipo (`diagram-design`) | Arquivo | O que cobre |
| :--- | :--- | :--- | :--- |
| **Arquitetura geral** | Architecture | `docs/diagrams/architecture.html` | Cliente web/celular, servidor Rust (Axum + Topcoat + Tokio), extrator CIELAB, motor subtrativo Beer-Lambert (10 bandas + CIEDE2000) e persistência local (SQLite WAL + disco) |
| **Fluxo principal** | Flowchart | `docs/diagrams/main-flow.html` | Jornada do pintor: login, marcação da bancada Acrilex (95 cores), upload de foto, extração/conta-gotas, cálculo de gotas + %, alerta de tinta faltante e prato interativo |
| **Modelo de dados** | Database schema | `docs/diagrams/data-model.html` | Tabelas físicas SQLite (`users`, `paints`, `user_paints`, `projects`, `project_colors`), tipos SQL, FKs por coluna e regras `ON DELETE` |
| **Motor de mistura** | Steps | `docs/diagrams/mixing-engine.html` | Cinco etapas da foto à receita: upload, extração de cores, motor subtrativo Beer-Lambert, ajuste por CIEDE2000 e receita em gotas. Versões em PNG em `docs/img/` |

## Matriz de estados por tela

| Tela | Estado normal | Carregando | Vazio | Erro |
| :--- | :--- | :--- | :--- | :--- |
| **Login / Cadastro** | Formulário de e-mail e senha + link entre entrar/criar conta | Botão desabilitado com indicador "Entrando..." | N/A | Aviso claro acima do formulário (e-mail já cadastrado ou credenciais inválidas) mantendo o e-mail preenchido |
| **Minha Bancada (Acrilex)** | Grade de swatches Acrilex Acrílica Fosca com busca, filtro por família, toggle de posse e ajuste de força | Skeleton de cartões de tinta | Busca sem resultado ("Nenhuma cor encontrada" + botão limpar filtro) ou bancada zerada (dica para marcar Branco, Preto e primárias) | Banner de erro ao salvar alteração com botão "Tentar novamente" |
| **Lista de Projetos** | Cartões com miniatura da foto, tipo (`Pintura` ou `Miniatura`), total de cores e data | Skeleton de cartões de projeto | Ilustração leve + "Crie seu primeiro projeto enviando uma foto" + botão **Novo projeto** | Mensagem de falha ao listar projetos + botão recarregar |
| **Novo Projeto (Upload)** | Campos de nome, categoria (`Pintura` / `Miniatura`) e área de envio de foto | Barra/estado "Analisando cores da imagem..." | Área de arrastar/escolher foto com formatos aceitos (`JPG, PNG, WebP até 10 MB`) | Validação imediata para formato inválido ou arquivo acima de 10 MB sem perder o nome preenchido |
| **Detalhe do Projeto e Receitas** | Foto com conta-gotas acima da dobra, paleta rápida clicável no topo, cartões com comparação `Alvo vs Mistura`, barra proporcional visual, receita em **gotas + %**, alerta de tinta faltante e prato interativo | Skeleton/status ao recalcular ou trocar lote | Se usuário tiver menos de 2 tintas na bancada: aviso claro com atalho direto para **Minha Bancada** | Erro ao processar conta-gotas ou salvar receita com opção de tentar novamente sem perder ajustes do prato |

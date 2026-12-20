# Mistura Tintas

Aplicativo web responsivo em **Rust** para artistas, artesãos e pintores de miniaturas descobrirem **como misturar suas próprias tintas Acrilex** para atingir as cores essenciais de qualquer imagem de referência (pintura, tela ou miniatura/boneco), com receitas práticas em **gotas inteiras e porcentagens**.

> **Status:** MVP completo e funcional em ambiente local (hospedagem/subdomínio a definir).

## Funcionalidades

- **Contas individuais e sessões seguras:** cadastro, login e logout com hash `argon2id` e sessões `HttpOnly` / `SameSite=Lax`.
- **Catálogo oficial Acrilex Acrílica Fosca:** 95 cores oficiais pré-carregadas (`data/acrilex_acrilica_fosca.json`) com código, nome, família e referência cromática.
- **Minha Bancada:** cada conta marca os potes Acrilex que possui, filtra por família ou busca por nome/código e pode calibrar a força de tingimento (`Fraca`, `Padrão`, `Forte`) por pote.
- **Projetos com foto (Pintura ou Miniatura):** upload validado (`JPG`, `PNG`, `WebP` até 10 MB), redimensionamento automático para até `800px` e extração de **4 a 8 cores essenciais** em CIELAB (`k-means++`).
- **Conta-gotas na imagem:** clique/toque direto na foto para pescar detalhes (média 3x3 pixels), nomear e calcular a receita imediatamente.
- **Paleta rápida do projeto:** visão de todas as cores extraídas no topo com atalho direto para cada receita.
- **Motor subtrativo de mistura (Beer-Lambert em 10 bandas + CIEDE2000):** gera receitas usando **exclusivamente as tintas da bancada da conta**, com gotas inteiras (`10`, `20` ou `40` gotas), porcentagens fechando `100%`, barra proporcional visual, comparação `Alvo vs Mistura` e alerta de família faltante.
- **Prato interativo de mistura:** ajuste `+1 / -1` gota em tempo real no navegador, teste outras tintas da bancada e salve a receita customizada no caderno do projeto.
- **Paletas & Misturas Salvas (`/paletas`):** salve a paleta inteira de um projeto ou uma mistura individual (preservando ajustes manuais feitos no prato) para reaplicar em novos projetos com isolamento por conta.
- **Capa de Ateliê:** abertura em galeria escura com miniatura em primer cinza que se revela pintada ao passar o cursor, clicar ou usar o teclado (`assets/hero-miniature.png` e `assets/hero-miniature-painted.png`), inclinação 3D suave e textura de papel pontilhado no app.

## Stack técnica

- **Backend e UI:** Rust, Axum, Topcoat (`0.12.1`), Tokio, Tailwind CSS integrado (`build.rs`), Iconify (`lucide`) e Fontsource (`Instrument Serif`, `Geist`, `Geist Mono`)
- **Banco de dados:** SQLite (modo WAL + foreign keys) via SQLx com migrations automáticas (`migrations/0001_initial.sql`, `migrations/0002_saved_palettes_and_mixes.sql`)
- **Processamento de imagem e cor:** crate `image`, clustering CIELAB `k-means++`, mistura espectral subtrativa (Beer-Lambert 10 bandas) e métrica perceptual CIEDE2000
- **Segurança:** `argon2id`, validação real de assinatura de imagem, isolamento completo por conta e cabeçalhos de segurança (CSP)

## Como rodar localmente

Pré-requisito: [Rust toolchain](https://rustup.rs/) (edição 2024).

```bash
# Clonar o repositório
git clone https://github.com/Tyonh/mistura-tintas.git
cd mistura-tintas

# Rodar os testes automatizados (18 testes unitários e de integração)
cargo test

# Subir o servidor local (padrão: http://127.0.0.1:3000)
cargo run
```

Para expor na rede local ou Tailscale em outra porta:

```bash
HOST=0.0.0.0 PORT=3080 cargo run
```

### Variáveis de ambiente opcionais

| Variável | Padrão | Descrição |
| :--- | :--- | :--- |
| `HOST` | `127.0.0.1` | Endereço de bind do servidor (`0.0.0.0` para rede local/Tailscale) |
| `PORT` | `3000` | Porta HTTP |
| `DATABASE_URL` | `sqlite://dados/mistura_tintas.db?mode=rwc` | Caminho do banco SQLite |
| `UPLOAD_DIR` | `dados/uploads` | Diretório local das fotos redimensionadas dos projetos |
| `COOKIE_SECURE` | `false` | Defina `true` quando servir atrás de HTTPS em produção |

## Documentação e diagramas

- [Especificação (SDD)](docs/SPEC.md)
- [Fluxos e matriz de estados](docs/FLOWS.md)
- [Guia visual e tokens de design](docs/DESIGN.md)
- [Fila de tarefas concluídas (`T-01` a `T-08`)](docs/TASKS.md)
- **Diagramas interativos HTML/SVG** (criados com a paleta editorial do projeto):
  - [Arquitetura do sistema](docs/diagrams/architecture.html)
  - [Fluxo principal](docs/diagrams/main-flow.html)
  - [Modelo de dados SQLite](docs/diagrams/data-model.html)

# Mistura Tintas

Aplicativo web responsivo em **Rust** para artistas, artesãos e pintores de miniaturas descobrirem **como misturar suas próprias tintas Acrilex** para atingir as cores essenciais de qualquer imagem de referência (pintura, tela ou miniatura/boneco), com receitas práticas em **gotas inteiras e porcentagens**.

![Rust](https://img.shields.io/badge/Rust-2024-orange)

> **English summary:** a Rust web app that helps painters mix their own Acrilex paints to match the colours of a reference photo, with recipes in whole drops and percentages.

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
- **Capa de Ateliê:** abertura em quadro escuro de galeria com arte de miniatura em primer cinza (`assets/hero-miniature.jpg`), efeito de inclinação 3D suave e textura de papel pontilhado no app.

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

# Rodar os testes (unidade, integração e segurança)
cargo test

# Subir o servidor local (padrão: http://127.0.0.1:3000)
cargo run
```

Para acessar de outro aparelho, mantenha o servidor em `127.0.0.1` e publique por um proxy com HTTPS em rede privada (por exemplo, Tailscale Serve), com `COOKIE_SECURE=true`.

## Configuração

O programa não lê `.env` sozinho: exporte as variáveis ([`.env.example`](.env.example)). Nenhuma é obrigatória.

| Variável | Exemplo | Para quê |
| :--- | :--- | :--- |
| `HOST` | `127.0.0.1` | Endereço em que o servidor escuta |
| `PORT` | `3000` | Porta HTTP |
| `MISTURA_DADOS` | `dados` | Pasta do banco SQLite e das fotos |
| `COOKIE_SECURE` | `false` | `true` quando servir por HTTPS |
| `RUST_LOG` | `mistura_tintas=info` | Nível de log |

## Arquitetura

```mermaid
flowchart LR
  N[Navegador] --> S[Servidor Rust] --> B[(SQLite)]
  S --> F[Fotos em disco]
```

## Estrutura

```
src/         código do servidor
assets/      imagens e JavaScript da interface
data/        catálogo de cores
migrations/  esquema do banco
docs/        especificação, fluxos e diagramas
```

## Segurança

Veja [SECURITY.md](SECURITY.md). Feito para uso pessoal em rede privada, não para ficar exposto na internet.

## Roadmap

- [ ] Troca de senha e exclusão de conta
- [ ] Cota de projetos e disco por conta
- [ ] Testes e `cargo audit` na CI
- [ ] Backup documentado e testado

## Licença e créditos

Licença ainda não definida. Catálogo de cores baseado na linha Acrilex Acrílica Fosca (marca do respectivo fabricante); ícones Lucide; fontes Instrument Serif e Geist.

## Documentação e diagramas

- [Especificação (SDD)](docs/SPEC.md)
- [Fluxos e matriz de estados](docs/FLOWS.md)
- [Guia visual e tokens de design](docs/DESIGN.md)
- [Fila de tarefas concluídas (`T-01` a `T-08`)](docs/TASKS.md)
- **Diagramas interativos HTML/SVG** (criados com a paleta editorial do projeto):
  - [Arquitetura do sistema](docs/diagrams/architecture.html)
  - [Fluxo principal](docs/diagrams/main-flow.html)
  - [Modelo de dados SQLite](docs/diagrams/data-model.html)

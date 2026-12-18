# Guia Visual e Design do Front-end — Mistura Tintas

## Direção visual
- **Estilo:** Ateliê editorial limpo e tátil. Fundo neutro quente (lembrando papel/tela de pintura) para **não distorcer a percepção das cores reais das tintas**, com cartões claros, bordas sutis de 1px e foco absoluto nas amostras de cor e no prato de mistura.
- **Referências:**
  1. Imagem de referência do usuário: cartão de receita limpo com amostra grande da cor alvo, bolhas/fichas das tintas componentes com proporção clara e prato circular interativo de mistura.
  2. Cartelas físicas de pigmentos e cadernos de ateliê (tipografia serifada elegante para títulos + sans limpa para leitura rápida na bancada + mono apenas para códigos Acrilex, gotas e porcentagens).

## Tokens visuais
Estes tokens guiam tanto a interface em Tailwind CSS quanto os diagramas editoriais em `docs/diagrams/`:

- **Cores:**
  - Fundo principal (`paper`): `#f7f5f0` (papel quente de ateliê)
  - Superfície / cartões (`surface` / `paper-2`): `#ffffff` e `#eeeae1` (painéis secundários)
  - Texto principal (`ink`): `#1f2430` (grafite profundo)
  - Texto secundário (`muted`): `#525c6e` (ardósia)
  - Bordas / divisórias (`rule`): `rgba(31, 36, 48, 0.12)` / `#d4cfc4`
  - Cor de destaque primária (`accent`): `#b84a27` (terracota queimada — botões primários e estado ativo)
  - Links / ações auxiliares (`link`): `#2b5b9e`
  - Erro / Sucesso / Alerta: `#b42318` / `#1f7a4c` / `#b45309`
- **Tipografia (Fontsource integrado):**
  - Títulos principais: `Instrument Serif` (editorial, leve, 400)
  - Interface e corpo: `Geist` (ou `Plus Jakarta Sans` caso Geist não esteja no pacote Fontsource escolhido; registrar o pacote exato no setup)
  - Dados técnicos (códigos Acrilex, gotas, `%`, Delta-E): `Geist Mono` (tabular-nums)
- **Ícones (Iconify integrado):** `lucide` (traço fino e consistente: conta-gotas, gota, paleta, frasco, mais/menos, check)
- **Espaçamento e bordas (Tailwind CSS):**
  - Grade de `4px` / `8px`
  - Cartões principais: `rounded-xl` (`12px`) com borda `1px` (`border-[#d4cfc4]`), sem sombras pesadas
  - Amostras de cor (swatches): círculo ou quadrado `rounded-lg` com borda interna sutil (`ring-1 ring-black/10`) para que tintas claras (como Branco) continuem visíveis

## Componentes padrão
- **Base de UI:** Tailwind CSS + templates/componentes Topcoat reutilizáveis.
- **Swatch de Tinta (Acrilex):** Amostra de cor + nome oficial + código em mono (ex.: `519`) + badge de status (`Na bancada` / `Fora`).
- **Cartão de Receita:** Comparação lado a lado (`Cor Alvo` vs `Mistura`), selo de fidelidade (`94% próximo`), seletor de lote (`10 / 20 / 40 gotas`) e lista de ingredientes com barra proporcional, **gotas em destaque** e **porcentagem (%)**.
- **Prato Interativo de Mistura:** Círculo central mostrando a mistura ao vivo rodeado pelas tintas da receita com botões `-` e `+` por gota.
- **Visualizador de Referência (Conta-gotas):** Imagem do projeto com marcadores numerados das cores extraídas e lupa/ponto ativo ao clicar para pescar novas cores.
- **Regras:** Nunca usar fundo colorido forte atrás de amostras de tinta; manter sempre o fundo neutro `#f7f5f0` ou `#ffffff` para avaliação fiel de cor. Reutilizar botões, inputs, alertas e estados vazios padrão.

## Responsividade e acessibilidade
- **Mobile-first** (pensado para o celular apoiado na bancada ao lado dos potes de tinta), evoluindo para layout em 2 colunas no desktop (imagem + lista de cores à esquerda; receita + prato à direita).
- Botões de controle de gotas (`+` / `-`) com área mínima de toque de `44x44px`.
- Contraste mínimo WCAG AA (`4.5:1`) em todos os textos; nunca depender só de cor para indicar erro ou falta de tinta (usar ícone + texto claro).
- Foco visível por teclado em todos os controles interativos.

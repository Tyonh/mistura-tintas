use topcoat::{
    Result,
    context::Cx,
    font::{self, fontsource::fontsource_font},
    icon::{IconData, icon, iconify::iconify_icon},
    view::{Child, View, component, view},
};

pub const INSTRUMENT_SERIF: font::Font = fontsource_font!(INSTRUMENT_SERIF, weight: [400]);
pub const GEIST: font::Font = fontsource_font!(GEIST, weight: [400, 500, 600]);
pub const GEIST_MONO: font::Font = fontsource_font!(GEIST_MONO, weight: [400, 500]);

pub const ICON_PALETTE: IconData = iconify_icon!("lucide:palette");
pub const ICON_DROPLET: IconData = iconify_icon!("lucide:droplet");
pub const ICON_PIPETTE: IconData = iconify_icon!("lucide:pipette");
pub const ICON_LAYERS: IconData = iconify_icon!("lucide:layers");
pub const ICON_LOG_OUT: IconData = iconify_icon!("lucide:log-out");
pub const ICON_ALERT: IconData = iconify_icon!("lucide:alert-circle");
pub const ICON_SEARCH: IconData = iconify_icon!("lucide:search");
pub const ICON_CHECK: IconData = iconify_icon!("lucide:check");
pub const ICON_PLUS: IconData = iconify_icon!("lucide:plus");
pub const ICON_SLIDERS: IconData = iconify_icon!("lucide:sliders-horizontal");
pub const ICON_SPARKLES: IconData = iconify_icon!("lucide:sparkles");
pub const ICON_UPLOAD: IconData = iconify_icon!("lucide:upload");
pub const ICON_IMAGE: IconData = iconify_icon!("lucide:image");
pub const ICON_TRASH: IconData = iconify_icon!("lucide:trash-2");
pub const ICON_ARROW_LEFT: IconData = iconify_icon!("lucide:arrow-left");
pub const ICON_REFRESH: IconData = iconify_icon!("lucide:refresh-cw");
pub const ICON_SAVE: IconData = iconify_icon!("lucide:save");
pub const ICON_BOOKMARK: IconData = iconify_icon!("lucide:bookmark");
pub const ICON_BOOKMARK_PLUS: IconData = iconify_icon!("lucide:bookmark-plus");

#[component]
pub async fn shell(
    cx: &Cx,
    title: &str,
    #[default] active: Option<&str>,
    #[default] user_email: Option<String>,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    let nav_bancada = active == Some("bancada");
    let nav_projetos = active == Some("projetos");
    let nav_paletas = active == Some("paletas");

    Ok(view! {
        <!DOCTYPE html>
        <html lang="pt-BR">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
                <title>(title) " · Mistura Tintas"</title>
                font::link(font: INSTRUMENT_SERIF)
                font::link(font: GEIST)
                font::link(font: GEIST_MONO)
                <link rel="stylesheet" href="/assets/app.css">
                <script src="/assets/app.js" defer=(true)></script>
            </head>
            <body class="min-h-screen overflow-x-hidden bg-paper text-ink antialiased">
                <header class="sticky top-0 z-20 border-b border-rule bg-[#0d0f13]/92 backdrop-blur-md">
                    <div class="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2.5 px-4 py-2.5 sm:px-6">
                        <a href="/" class="group flex items-center gap-2.5 text-ink no-underline">
                            <span class="flex h-9 w-9 shrink-0 items-center justify-center border border-accent/60 bg-accent/15 text-accent transition group-hover:bg-accent group-hover:text-white">
                                icon(data: ICON_PALETTE, label: "Mistura Tintas")
                            </span>
                            <div>
                                <span class="block font-editorial text-xl leading-none">"Mistura Tintas"</span>
                                <span class="block font-mono text-[10px] uppercase tracking-[0.16em] text-muted">"Ateliê · Catálogo Acrilex"</span>
                            </div>
                        </a>

                        <nav aria-label="Navegação principal" class="flex items-center gap-1 sm:gap-2">
                            <a
                                href="/bancada"
                                class=(if nav_bancada {
                                    "inline-flex min-h-[40px] items-center rounded-lg border border-accent/30 bg-accent/10 px-3 py-2 text-sm font-medium text-accent"
                                } else {
                                    "inline-flex min-h-[40px] items-center rounded-lg px-3 py-2 text-sm font-medium text-muted transition hover:bg-paper-2 hover:text-ink"
                                })
                            >
                                "Minha Bancada"
                            </a>
                            <a
                                href="/projetos"
                                class=(if nav_projetos {
                                    "inline-flex min-h-[40px] items-center rounded-lg border border-accent/30 bg-accent/10 px-3 py-2 text-sm font-medium text-accent"
                                } else {
                                    "inline-flex min-h-[40px] items-center rounded-lg px-3 py-2 text-sm font-medium text-muted transition hover:bg-paper-2 hover:text-ink"
                                })
                            >
                                "Projetos"
                            </a>
                            <a
                                href="/paletas"
                                class=(if nav_paletas {
                                    "inline-flex min-h-[40px] items-center rounded-lg border border-accent/30 bg-accent/10 px-3 py-2 text-sm font-medium text-accent"
                                } else {
                                    "inline-flex min-h-[40px] items-center rounded-lg px-3 py-2 text-sm font-medium text-muted transition hover:bg-paper-2 hover:text-ink"
                                })
                            >
                                "Paletas"
                            </a>

                            if let Some(email) = user_email.as_deref() {
                                <div class="ml-1 flex items-center gap-2 border-l border-rule pl-2 sm:pl-3">
                                    <span class="hidden max-w-[180px] truncate font-mono text-xs text-muted md:inline" title=(email)>
                                        (email)
                                    </span>
                                    <form method="post" action="/sair" class="inline">
                                        <button
                                            type="submit"
                                            class="inline-flex min-h-[40px] items-center gap-1.5 rounded-lg border border-rule bg-paper px-3 py-1.5 text-xs font-medium text-ink transition hover:bg-paper-2"
                                        >
                                            icon(data: ICON_LOG_OUT)
                                            "Sair"
                                        </button>
                                    </form>
                                </div>
                            } else {
                                <div class="ml-1 flex items-center gap-1.5 border-l border-rule pl-2 sm:pl-3">
                                    <a
                                        href="/entrar"
                                        class="inline-flex min-h-[40px] items-center rounded-lg px-3 py-2 text-sm font-medium text-ink hover:bg-paper-2"
                                    >
                                        "Entrar"
                                    </a>
                                    <a
                                        href="/cadastro"
                                        class="inline-flex min-h-[40px] items-center rounded-lg bg-accent px-3.5 py-2 text-sm font-medium text-white transition hover:bg-accent-hover"
                                    >
                                        "Criar conta"
                                    </a>
                                </div>
                            }
                        </nav>
                    </div>
                </header>

                <main class="mx-auto max-w-6xl px-4 py-6 sm:px-6 sm:py-8">
                    (child)
                </main>

                <footer class="mt-10 border-t border-rule bg-[#0d0f13]/80">
                    <div class="mx-auto flex max-w-6xl flex-wrap items-center justify-between gap-2 px-4 py-4 font-mono text-[11px] text-muted sm:px-6">
                        <span>"MISTURA TINTAS · ATELIÊ DE MISTURA SUBTRATIVA"</span>
                        <span>"95 CORES ACRILEX ACRÍLICA FOSCA · RECEITAS EM GOTAS"</span>
                    </div>
                </footer>
            </body>
        </html>
    })
}

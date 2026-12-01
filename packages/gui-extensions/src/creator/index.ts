import { Schema } from "effect"
import { CreatorPlugin } from "@opencode/schema/creator-plugin"
import { Extension, Store } from "../sdk"
import en from "./i18n/en"

export default Extension.define({
  id: "creator",
  stores: {
    presentation: Store.global(Schema.Struct({ plugins: Schema.Record(Schema.String, CreatorPlugin.Presentation) }), {
      plugins: {},
    }),
    foreground: Store.session(
      Schema.Struct({
        panel: Schema.optional(
          Schema.Struct({
            id: Schema.String,
            title: Schema.String,
            placement: Schema.Literals(["center", "workspace"]),
          }),
        ),
      }),
      {},
    ),
  },
  i18n: {
    en,
    br: {
      "presentation.settings": "Aparência do plugin",
      "presentation.reset": "Restaurar padrão do plugin",
      "presentation.back": "Conversa",
      "presentation.shortcut": "Atalho na conversa",
      "presentation.placement": "Abrir em",
      "presentation.icon": "Ícone",
      "presentation.color": "Cor do botão",
      "presentation.value.text": "Texto",
      "presentation.value.icon": "Ícone",
      "presentation.value.both": "Ícone e texto",
      "presentation.value.hidden": "Oculto",
      "presentation.value.right": "Painel direito",
      "presentation.value.center": "Coluna central",
      "presentation.value.workspace": "Área de trabalho inteira",
      "presentation.value.grid-plus": "Grade",
      "presentation.value.search": "Busca",
      "presentation.value.folder": "Pasta",
      "presentation.value.terminal": "Terminal",
      "presentation.value.globe": "Globo",
      "presentation.value.neutral": "Padrão",
      "presentation.value.accent": "Destaque",
      "presentation.value.red": "Vermelho",
      "presentation.value.green": "Verde",
      "presentation.value.amber": "Âmbar",
      "plugins.panel.details": "Detalhes",
      "plugins.panel.open": "Abrir {{title}}",
      "plugins.scope.choose": "Disponível em",
      "plugins.scope.project": "Este projeto",
      "plugins.scope.server": "Todos os projetos deste servidor",
      "plugins.panel.reading": "Lendo de {{server}}…",
      "plugins.panel.unavailable": "Este plugin está indisponível no projeto atual.",
      "plugins.panel.refresh": "Atualizar",
    },
  },
})

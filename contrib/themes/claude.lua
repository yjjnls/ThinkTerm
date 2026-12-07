-- A Claude-app-flavoured theme for ThinkTerm.
--
-- Copy the parts you want into your own `thinkterm.lua`, or load this file:
--
--   local claude = dofile(os.getenv('HOME') .. '/.config/thinkterm/claude.lua')
--   return {
--     color_schemes = { ['Claude'] = claude.colors },
--     color_scheme = 'Claude',
--     ui_colors = claude.ui_colors,
--   }
--
-- The terminal palette and the interface colours are separately
-- customisable: `colors` feeds the terminal, `ui_colors` the chrome around
-- it (sidebar, tab bar, cards).  Values are the Claude desktop app's warm
-- near-black grounds with its orange accent; adjust to taste.

return {
  colors = {
    foreground = '#F5F4EF',
    background = '#262624',
    cursor_bg = '#D97757',
    cursor_fg = '#1F1E1D',
    cursor_border = '#D97757',
    selection_fg = '#F5F4EF',
    selection_bg = '#3D3D3A',
    scrollbar_thumb = '#3E3E38',
    split = '#3E3E38',
    ansi = {
      '#1F1E1D',
      '#E5534B',
      '#7FB069',
      '#E0B05C',
      '#7A9CC6',
      '#C08FC0',
      '#6FB3B8',
      '#E8E6DF',
    },
    brights = {
      '#5C5A55',
      '#FF6B61',
      '#95C97D',
      '#F2C879',
      '#93B5DD',
      '#D6A8D6',
      '#89CBD0',
      '#FFFFFF',
    },
  },

  ui_colors = {
    window_bg = '#1F1E1D',
    sidebar_bg = '#262624',
    workspace_sidebar_bg = '#1A1918',
    header_bg = '#1F1E1D',
    separator = '#3E3E38',
    control_bg = '#30302E',
    control_hover_bg = '#3A3A36',
    control_pressed_bg = '#2A2A27',
    control_border = '#3E3E38',
    sidebar_button_bg = '#30302E',
    sidebar_button_hover_bg = '#3A3A36',
    sidebar_row_hover_bg = '#2E2E2B',
    sidebar_row_pressed_bg = '#3A3A36',
    sidebar_row_active_bg = '#3A3A36',
    sidebar_row_active_border = '#D97757',
    selected_bg = '#3A3A36',
    accent = '#D97757',
    accent_hover = '#E08A6B',
    on_accent = '#1F1E1D',
    danger = '#E5534B',
    track_off = '#3E3E38',
    card_bg = '#30302E',
    group_bg = '#262624',
    text = '#F5F4EF',
    secondary_text = '#C9C6BE',
    muted_text = '#A8A5A0',
    selected_text = '#F5F4EF',
    scrollbar_thumb = '#3E3E38',
    spelling_error = '#E5534B',
  },
}

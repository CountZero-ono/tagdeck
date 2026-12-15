import 'package:material_ui/material_ui.dart';

/// Semantic color tokens for TagDeck's Swinsian-inspired Light and Dark themes.
@immutable
class TagDeckPalette extends ThemeExtension<TagDeckPalette> {
  const TagDeckPalette({
    required this.bgApp,
    required this.bgToolbar,
    required this.bgSidebar,
    required this.bgSidebarFooter,
    required this.bgPane,
    required this.bgPaneHeader,
    required this.bgPaneSubHeader,
    required this.bgTableHeader,
    required this.bgRowEven,
    required this.bgRowOdd,
    required this.bgInput,
    required this.bgChip,
    required this.bgChipSubtle,
    required this.bgMenu,
    required this.bgSelected,
    required this.bgSelectedSubtle,
    required this.border,
    required this.borderStrong,
    required this.textPrimary,
    required this.textSecondary,
    required this.textMuted,
    required this.textFaint,
    required this.textOnSelected,
    required this.textOnSelectedSubtle,
    required this.textOnSelectedChip,
    required this.accent,
    required this.accentText,
    required this.accentBorder,
    required this.amber,
    required this.amberBorder,
    required this.amberBg,
    required this.success,
    required this.danger,
    required this.dangerBg,
    required this.dangerText,
  });

  final Color bgApp;
  final Color bgToolbar;
  final Color bgSidebar;
  final Color bgSidebarFooter;
  final Color bgPane;
  final Color bgPaneHeader;
  final Color bgPaneSubHeader;
  final Color bgTableHeader;
  final Color bgRowEven;
  final Color bgRowOdd;
  final Color bgInput;
  final Color bgChip;
  final Color bgChipSubtle;
  final Color bgMenu;
  final Color bgSelected;
  final Color bgSelectedSubtle;
  final Color border;
  final Color borderStrong;
  final Color textPrimary;
  final Color textSecondary;
  final Color textMuted;
  final Color textFaint;
  final Color textOnSelected;
  final Color textOnSelectedSubtle;
  final Color textOnSelectedChip;
  final Color accent;
  final Color accentText;
  final Color accentBorder;
  final Color amber;
  final Color amberBorder;
  final Color amberBg;
  final Color success;
  final Color danger;
  final Color dangerBg;
  final Color dangerText;

  static const TagDeckPalette dark = TagDeckPalette(
    bgApp: Color(0xFF101318),
    bgToolbar: Color(0xFF161B22),
    bgSidebar: Color(0xFF13171E),
    bgSidebarFooter: Color(0xFF10141B),
    bgPane: Color(0xFF12161D),
    bgPaneHeader: Color(0xFF171B23),
    bgPaneSubHeader: Color(0xFF1A1F28),
    bgTableHeader: Color(0xFF1E222A),
    bgRowEven: Color(0xFF14171D),
    bgRowOdd: Color(0xFF181C23),
    bgInput: Color(0xFF0D1117),
    bgChip: Color(0xFF21262F),
    bgChipSubtle: Color(0xFF1B2028),
    bgMenu: Color(0xFF1C212B),
    bgSelected: Color(0xFF214A7A),
    bgSelectedSubtle: Color(0xFF1F3B5C),
    border: Color(0xFF282E38),
    borderStrong: Color(0xFF333B48),
    textPrimary: Color(0xFFE6EDF3),
    textSecondary: Color(0xFFC9D1D9),
    textMuted: Color(0xFF8B949E),
    textFaint: Color(0xFF7D8590),
    textOnSelected: Color(0xFFF0F6FC),
    textOnSelectedSubtle: Color(0xFFA5D6FF),
    textOnSelectedChip: Color(0xFFF0F6FC),
    accent: Color(0xFF58A6FF),
    accentText: Color(0xFF79C0FF),
    accentBorder: Color(0xFF388BFD),
    amber: Color(0xFFE3B341),
    amberBorder: Color(0xFFD29922),
    amberBg: Color(0xFF231D12),
    success: Color(0xFF7EE787),
    danger: Color(0xFFF85149),
    dangerBg: Color(0xFF3D1418),
    dangerText: Color(0xFFFFB1B0),
  );

  static const TagDeckPalette light = TagDeckPalette(
    bgApp: Color(0xFFF5F6F8),
    bgToolbar: Color(0xFFECEEF2),
    bgSidebar: Color(0xFFF0F2F5),
    bgSidebarFooter: Color(0xFFE8EBF0),
    bgPane: Color(0xFFFFFFFF),
    bgPaneHeader: Color(0xFFEEF0F4),
    bgPaneSubHeader: Color(0xFFF3F5F8),
    bgTableHeader: Color(0xFFEAECEF),
    bgRowEven: Color(0xFFFFFFFF),
    bgRowOdd: Color(0xFFF6F8FA),
    bgInput: Color(0xFFFFFFFF),
    bgChip: Color(0xFFE2E6EC),
    bgChipSubtle: Color(0xFFEAEEF3),
    bgMenu: Color(0xFFFFFFFF),
    bgSelected: Color(0xFF0969DA),
    bgSelectedSubtle: Color(0xFFDDF0FF),
    border: Color(0xFFD0D7DE),
    borderStrong: Color(0xFFBCC5CF),
    textPrimary: Color(0xFF1F2328),
    textSecondary: Color(0xFF3B434B),
    textMuted: Color(0xFF59636E),
    textFaint: Color(0xFF6E7781),
    textOnSelected: Color(0xFFFFFFFF),
    textOnSelectedSubtle: Color(0xFFD0E8FF),
    textOnSelectedChip: Color(0xFF0550AE),
    accent: Color(0xFF0969DA),
    accentText: Color(0xFF0550AE),
    accentBorder: Color(0xFF0969DA),
    amber: Color(0xFF9A6700),
    amberBorder: Color(0xFFBF8700),
    amberBg: Color(0xFFFFF8C5),
    success: Color(0xFF1A7F37),
    danger: Color(0xFFCF222E),
    dangerBg: Color(0xFFFFEBE9),
    dangerText: Color(0xFFA40E26),
  );

  static TagDeckPalette of(BuildContext context) {
    final ext = Theme.of(context).extension<TagDeckPalette>();
    if (ext != null) return ext;
    return Theme.of(context).brightness == Brightness.light ? light : dark;
  }

  @override
  TagDeckPalette copyWith({
    Color? bgApp,
    Color? bgToolbar,
    Color? bgSidebar,
    Color? bgSidebarFooter,
    Color? bgPane,
    Color? bgPaneHeader,
    Color? bgPaneSubHeader,
    Color? bgTableHeader,
    Color? bgRowEven,
    Color? bgRowOdd,
    Color? bgInput,
    Color? bgChip,
    Color? bgChipSubtle,
    Color? bgMenu,
    Color? bgSelected,
    Color? bgSelectedSubtle,
    Color? border,
    Color? borderStrong,
    Color? textPrimary,
    Color? textSecondary,
    Color? textMuted,
    Color? textFaint,
    Color? textOnSelected,
    Color? textOnSelectedSubtle,
    Color? textOnSelectedChip,
    Color? accent,
    Color? accentText,
    Color? accentBorder,
    Color? amber,
    Color? amberBorder,
    Color? amberBg,
    Color? success,
    Color? danger,
    Color? dangerBg,
    Color? dangerText,
  }) {
    return TagDeckPalette(
      bgApp: bgApp ?? this.bgApp,
      bgToolbar: bgToolbar ?? this.bgToolbar,
      bgSidebar: bgSidebar ?? this.bgSidebar,
      bgSidebarFooter: bgSidebarFooter ?? this.bgSidebarFooter,
      bgPane: bgPane ?? this.bgPane,
      bgPaneHeader: bgPaneHeader ?? this.bgPaneHeader,
      bgPaneSubHeader: bgPaneSubHeader ?? this.bgPaneSubHeader,
      bgTableHeader: bgTableHeader ?? this.bgTableHeader,
      bgRowEven: bgRowEven ?? this.bgRowEven,
      bgRowOdd: bgRowOdd ?? this.bgRowOdd,
      bgInput: bgInput ?? this.bgInput,
      bgChip: bgChip ?? this.bgChip,
      bgChipSubtle: bgChipSubtle ?? this.bgChipSubtle,
      bgMenu: bgMenu ?? this.bgMenu,
      bgSelected: bgSelected ?? this.bgSelected,
      bgSelectedSubtle: bgSelectedSubtle ?? this.bgSelectedSubtle,
      border: border ?? this.border,
      borderStrong: borderStrong ?? this.borderStrong,
      textPrimary: textPrimary ?? this.textPrimary,
      textSecondary: textSecondary ?? this.textSecondary,
      textMuted: textMuted ?? this.textMuted,
      textFaint: textFaint ?? this.textFaint,
      textOnSelected: textOnSelected ?? this.textOnSelected,
      textOnSelectedSubtle: textOnSelectedSubtle ?? this.textOnSelectedSubtle,
      textOnSelectedChip: textOnSelectedChip ?? this.textOnSelectedChip,
      accent: accent ?? this.accent,
      accentText: accentText ?? this.accentText,
      accentBorder: accentBorder ?? this.accentBorder,
      amber: amber ?? this.amber,
      amberBorder: amberBorder ?? this.amberBorder,
      amberBg: amberBg ?? this.amberBg,
      success: success ?? this.success,
      danger: danger ?? this.danger,
      dangerBg: dangerBg ?? this.dangerBg,
      dangerText: dangerText ?? this.dangerText,
    );
  }

  @override
  TagDeckPalette lerp(ThemeExtension<TagDeckPalette>? other, double t) {
    if (other is! TagDeckPalette) return this;
    return TagDeckPalette(
      bgApp: Color.lerp(bgApp, other.bgApp, t)!,
      bgToolbar: Color.lerp(bgToolbar, other.bgToolbar, t)!,
      bgSidebar: Color.lerp(bgSidebar, other.bgSidebar, t)!,
      bgSidebarFooter: Color.lerp(bgSidebarFooter, other.bgSidebarFooter, t)!,
      bgPane: Color.lerp(bgPane, other.bgPane, t)!,
      bgPaneHeader: Color.lerp(bgPaneHeader, other.bgPaneHeader, t)!,
      bgPaneSubHeader: Color.lerp(bgPaneSubHeader, other.bgPaneSubHeader, t)!,
      bgTableHeader: Color.lerp(bgTableHeader, other.bgTableHeader, t)!,
      bgRowEven: Color.lerp(bgRowEven, other.bgRowEven, t)!,
      bgRowOdd: Color.lerp(bgRowOdd, other.bgRowOdd, t)!,
      bgInput: Color.lerp(bgInput, other.bgInput, t)!,
      bgChip: Color.lerp(bgChip, other.bgChip, t)!,
      bgChipSubtle: Color.lerp(bgChipSubtle, other.bgChipSubtle, t)!,
      bgMenu: Color.lerp(bgMenu, other.bgMenu, t)!,
      bgSelected: Color.lerp(bgSelected, other.bgSelected, t)!,
      bgSelectedSubtle: Color.lerp(bgSelectedSubtle, other.bgSelectedSubtle, t)!,
      border: Color.lerp(border, other.border, t)!,
      borderStrong: Color.lerp(borderStrong, other.borderStrong, t)!,
      textPrimary: Color.lerp(textPrimary, other.textPrimary, t)!,
      textSecondary: Color.lerp(textSecondary, other.textSecondary, t)!,
      textMuted: Color.lerp(textMuted, other.textMuted, t)!,
      textFaint: Color.lerp(textFaint, other.textFaint, t)!,
      textOnSelected: Color.lerp(textOnSelected, other.textOnSelected, t)!,
      textOnSelectedSubtle:
          Color.lerp(textOnSelectedSubtle, other.textOnSelectedSubtle, t)!,
      textOnSelectedChip:
          Color.lerp(textOnSelectedChip, other.textOnSelectedChip, t)!,
      accent: Color.lerp(accent, other.accent, t)!,
      accentText: Color.lerp(accentText, other.accentText, t)!,
      accentBorder: Color.lerp(accentBorder, other.accentBorder, t)!,
      amber: Color.lerp(amber, other.amber, t)!,
      amberBorder: Color.lerp(amberBorder, other.amberBorder, t)!,
      amberBg: Color.lerp(amberBg, other.amberBg, t)!,
      success: Color.lerp(success, other.success, t)!,
      danger: Color.lerp(danger, other.danger, t)!,
      dangerBg: Color.lerp(dangerBg, other.dangerBg, t)!,
      dangerText: Color.lerp(dangerText, other.dangerText, t)!,
    );
  }
}

class TagDeckTheme {
  static ScrollbarThemeData _scrollbarTheme(TagDeckPalette p) =>
      ScrollbarThemeData(
        thickness: WidgetStateProperty.resolveWith<double>(
          (states) =>
              states.contains(WidgetState.hovered) ||
                  states.contains(WidgetState.dragged)
              ? 6.0
              : 4.5,
        ),
        radius: const Radius.circular(3),
        crossAxisMargin: 2.0,
        mainAxisMargin: 2.0,
        trackVisibility: const WidgetStatePropertyAll<bool>(false),
        thumbColor: WidgetStateProperty.resolveWith<Color>(
          (states) => p.textMuted.withValues(
            alpha:
                states.contains(WidgetState.hovered) ||
                    states.contains(WidgetState.dragged)
                ? 0.55
                : 0.25,
          ),
        ),
      );

  static ThemeData dark() {
    const p = TagDeckPalette.dark;
    return ThemeData.dark(useMaterial3: true).copyWith(
      scaffoldBackgroundColor: p.bgApp,
      colorScheme: ColorScheme.dark(
        primary: p.accent,
        surface: p.bgToolbar,
      ),
      scrollbarTheme: _scrollbarTheme(p),
      extensions: const <ThemeExtension<dynamic>>[p],
    );
  }

  static ThemeData light() {
    const p = TagDeckPalette.light;
    return ThemeData.light(useMaterial3: true).copyWith(
      scaffoldBackgroundColor: p.bgApp,
      colorScheme: ColorScheme.light(
        primary: p.accent,
        surface: p.bgToolbar,
      ),
      scrollbarTheme: _scrollbarTheme(p),
      extensions: const <ThemeExtension<dynamic>>[p],
    );
  }
}

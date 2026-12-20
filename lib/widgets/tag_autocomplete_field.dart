import 'package:material_ui/material_ui.dart';
import 'package:tagdeck/theme/tagdeck_theme.dart';

const Map<String, String> _diacriticMap = <String, String>{
  'á': 'a', 'à': 'a', 'â': 'a', 'ä': 'a', 'ã': 'a', 'å': 'a', 'ā': 'a',
  'ă': 'a', 'ą': 'a',
  'æ': 'ae',
  'ç': 'c', 'ć': 'c', 'č': 'c', 'ĉ': 'c', 'ċ': 'c',
  'ď': 'd', 'đ': 'd',
  'é': 'e', 'è': 'e', 'ê': 'e', 'ë': 'e', 'ē': 'e', 'ĕ': 'e', 'ė': 'e',
  'ę': 'e', 'ě': 'e',
  'ğ': 'g', 'ĝ': 'g', 'ġ': 'g', 'ģ': 'g',
  'ĥ': 'h', 'ħ': 'h',
  'í': 'i', 'ì': 'i', 'î': 'i', 'ï': 'i', 'ĩ': 'i', 'ī': 'i', 'ĭ': 'i',
  'į': 'i', 'ı': 'i',
  'ĵ': 'j',
  'ķ': 'k',
  'ĺ': 'l', 'ļ': 'l', 'ľ': 'l', 'ŀ': 'l', 'ł': 'l',
  'ñ': 'n', 'ń': 'n', 'ņ': 'n', 'ň': 'n',
  'ó': 'o', 'ò': 'o', 'ô': 'o', 'ö': 'o', 'õ': 'o', 'ø': 'o', 'ō': 'o',
  'ŏ': 'o', 'ő': 'o',
  'œ': 'oe',
  'ŕ': 'r', 'ŗ': 'r', 'ř': 'r',
  'ś': 's', 'ŝ': 's', 'ş': 's', 'š': 's', 'ß': 'ss',
  'ţ': 't', 'ť': 't', 'ŧ': 't',
  'ú': 'u', 'ù': 'u', 'û': 'u', 'ü': 'u', 'ũ': 'u', 'ū': 'u', 'ŭ': 'u',
  'ů': 'u', 'ű': 'u', 'ų': 'u',
  'ŵ': 'w',
  'ý': 'y', 'ÿ': 'y', 'ŷ': 'y',
  'ź': 'z', 'ż': 'z', 'ž': 'z',
};

/// Lowercases and folds common Latin diacritics so `Andras` matches `András`
/// and `Schutz` matches `Schütz`.
String foldDiacritics(String input) {
  final lower = input.toLowerCase();
  final buf = StringBuffer();
  for (var i = 0; i < lower.length; i++) {
    final ch = lower[i];
    buf.write(_diacriticMap[ch] ?? ch);
  }
  return buf.toString();
}

/// Extracts the active query segment (after the last `;` for multi-value fields).
String extractActiveSegment(
  String text, {
  required bool multiValueSemicolon,
}) {
  if (!multiValueSemicolon) return text.trimLeft();
  final idx = text.lastIndexOf(';');
  if (idx < 0) return text.trimLeft();
  return text.substring(idx + 1).trimLeft();
}

/// Applies an accepted autocomplete suggestion into `currentText`, preserving
/// prior `;`-separated entries when [multiValueSemicolon] is true.
String applyAutocompleteSuggestion(
  String currentText,
  String suggestion, {
  required bool multiValueSemicolon,
}) {
  if (!multiValueSemicolon) return suggestion;
  final idx = currentText.lastIndexOf(';');
  if (idx < 0) return suggestion;
  final prefix = currentText.substring(0, idx + 1).trimRight();
  return '$prefix $suggestion';
}

/// Ranks existing library values for Swinsian/iTunes-style type-ahead:
/// prefix matches first, then substring matches, diacritic-insensitive.
List<String> rankAutocompleteCandidates(
  List<String> candidates,
  String rawQuery, {
  int limit = 12,
  bool multiValueSemicolon = false,
}) {
  final segment = extractActiveSegment(
    rawQuery,
    multiValueSemicolon: multiValueSemicolon,
  ).trim();
  if (segment.isEmpty || candidates.isEmpty) return const <String>[];

  final foldedQuery = foldDiacritics(segment);
  final prefixMatches = <String>[];
  final containsMatches = <String>[];

  for (final item in candidates) {
    final trimmed = item.trim();
    if (trimmed.isEmpty) continue;
    final folded = foldDiacritics(trimmed);
    if (folded.startsWith(foldedQuery)) {
      prefixMatches.add(trimmed);
    } else if (folded.contains(foldedQuery)) {
      containsMatches.add(trimmed);
    }
  }

  final combined = <String>[...prefixMatches, ...containsMatches];
  if (combined.length == 1 && combined.first == segment) {
    return const <String>[];
  }
  if (combined.length > limit) {
    return combined.sublist(0, limit);
  }
  return combined;
}

class TagAutocompleteField extends StatefulWidget {
  const TagAutocompleteField({
    super.key,
    this.fieldKey,
    required this.controller,
    required this.suggestionsProvider,
    this.onFocusPrefetch,
    this.onChanged,
    this.decoration,
    this.style,
    this.maxLines = 1,
    this.keyboardType,
    this.multiValueSemicolon = false,
  });

  final Key? fieldKey;
  final TextEditingController controller;
  final List<String> Function() suggestionsProvider;
  final VoidCallback? onFocusPrefetch;
  final ValueChanged<String>? onChanged;
  final InputDecoration? decoration;
  final TextStyle? style;
  final int maxLines;
  final TextInputType? keyboardType;
  final bool multiValueSemicolon;

  @override
  State<TagAutocompleteField> createState() => _TagAutocompleteFieldState();
}

class _TagAutocompleteFieldState extends State<TagAutocompleteField> {
  final FocusNode _focusNode = FocusNode();

  @override
  void initState() {
    super.initState();
    _focusNode.addListener(_onFocusChange);
  }

  @override
  void dispose() {
    _focusNode.removeListener(_onFocusChange);
    _focusNode.dispose();
    super.dispose();
  }

  void _onFocusChange() {
    if (_focusNode.hasFocus) {
      widget.onFocusPrefetch?.call();
    }
  }

  @override
  Widget build(BuildContext context) {
    final p = TagDeckPalette.of(context);

    return LayoutBuilder(
      builder: (context, constraints) {
        final menuWidth = constraints.maxWidth.isFinite
            ? constraints.maxWidth
            : 280.0;
        return RawAutocomplete<String>(
          textEditingController: widget.controller,
          focusNode: _focusNode,
          displayStringForOption: (opt) => applyAutocompleteSuggestion(
            widget.controller.text,
            opt,
            multiValueSemicolon: widget.multiValueSemicolon,
          ),
          optionsBuilder: (TextEditingValue value) {
            return rankAutocompleteCandidates(
              widget.suggestionsProvider(),
              value.text,
              multiValueSemicolon: widget.multiValueSemicolon,
            );
          },
          onSelected: (String selected) {
            final applied = applyAutocompleteSuggestion(
              widget.controller.text,
              selected,
              multiValueSemicolon: widget.multiValueSemicolon,
            );
            if (widget.controller.text != applied) {
              widget.controller.value = TextEditingValue(
                text: applied,
                selection: TextSelection.collapsed(offset: applied.length),
              );
            }
            widget.onChanged?.call(applied);
          },
          fieldViewBuilder: (
            context,
            textEditingController,
            focusNode,
            onFieldSubmitted,
          ) {
            return TextField(
              key: widget.fieldKey,
              controller: textEditingController,
              focusNode: focusNode,
              maxLines: widget.maxLines,
              keyboardType: widget.keyboardType,
              style: widget.style,
              decoration: widget.decoration,
              onChanged: widget.onChanged,
              onSubmitted: (_) => onFieldSubmitted(),
            );
          },
          optionsViewBuilder: (context, onSelected, options) {
            return Align(
              alignment: Alignment.topLeft,
              child: Material(
                elevation: 6,
                color: p.bgToolbar,
                borderRadius: BorderRadius.circular(5),
                child: Container(
                  width: menuWidth,
                  constraints: const BoxConstraints(maxHeight: 220),
                  decoration: BoxDecoration(
                    borderRadius: BorderRadius.circular(5),
                    border: Border.all(color: p.borderStrong),
                  ),
                  child: ListView.builder(
                    padding: const EdgeInsets.symmetric(vertical: 3),
                    shrinkWrap: true,
                    itemCount: options.length,
                    itemBuilder: (context, index) {
                      final option = options.elementAt(index);
                      final highlighted =
                          AutocompleteHighlightedOption.of(context) == index;
                      return InkWell(
                        onTap: () => onSelected(option),
                        child: Container(
                          padding: const EdgeInsets.symmetric(
                            horizontal: 8,
                            vertical: 5,
                          ),
                          color: highlighted
                              ? p.accent.withValues(alpha: 0.16)
                              : Colors.transparent,
                          child: Text(
                            option,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: TextStyle(
                              fontSize: 11.5,
                              color: highlighted ? p.accent : p.textPrimary,
                              fontWeight: highlighted
                                  ? FontWeight.w600
                                  : FontWeight.w400,
                            ),
                          ),
                        ),
                      );
                    },
                  ),
                ),
              ),
            );
          },
        );
      },
    );
  }
}

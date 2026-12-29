/// Reads a dotted [path] such as `state.muted` from [scope]. Missing paths read null.
dynamic readPath(Map<String, dynamic> scope, String path) {
  dynamic node = scope;
  for (final part in path.split('.')) {
    if (node is! Map) return null;
    node = node[part];
  }
  return node;
}

/// Evaluates a manifest value: `{bind: path}` reads [scope], `{when, then, else}` picks a
/// branch (anything but true selects else), and anything else is a literal.
dynamic evaluate(dynamic value, Map<String, dynamic> scope) {
  if (value is Map) {
    if (value.containsKey('bind')) return readPath(scope, value['bind'].toString());
    if (value.containsKey('when')) {
      return evaluate(evaluate(value['when'], scope) == true ? value['then'] : value['else'], scope);
    }
  }
  return value;
}

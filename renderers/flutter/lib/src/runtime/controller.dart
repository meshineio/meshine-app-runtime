import 'dart:async';

import 'package:flutter/foundation.dart';

import 'evaluate.dart';
import 'types.dart';

String _errorString(Object error) => error.toString();

/// A mounted block: its state, and the actions of its `on_mount` and component.
class BlockController extends ChangeNotifier {
  BlockController({
    required Map<String, dynamic> block,
    required this.context,
    required this.caller,
    this.errorUri = _errorString,
  }) : _block = block,
       state = Map<String, dynamic>.of((block['state'] as Map?)?.cast<String, dynamic>() ?? const {});

  final Map<String, dynamic> _block;
  final Map<String, dynamic> context;
  final ManifestCaller caller;
  final ErrorUri errorUri;
  final Map<String, dynamic> state;

  /// Whether a call is in flight. The renderer shows loading and disables the block.
  bool busy = false;

  /// The last failed call that had no on_error, shown by the renderer.
  Object? error;

  /// Whether `on_mount` has run once. Its refreshes after that don't show loading.
  bool loaded = false;

  bool _disposed = false;

  Timer? _refresh;

  Map<String, dynamic> get component => (_block['component'] as Map?)?.cast<String, dynamic>() ?? const {};

  Map<String, dynamic> get _scope => {'state': state, 'context': context};

  /// Evaluates [value] against the block's state and context.
  dynamic eval(dynamic value) => evaluate(value, _scope);

  /// Runs `on_mount`, if any, then again every `refresh` seconds while no call is in flight.
  Future<void> mount() async {
    await _run(_block['on_mount'], _scope);
    if (_disposed) return;
    loaded = true;
    _notify();
    final seconds = _block['refresh'];
    if (seconds is num && seconds > 0) {
      _refresh = Timer.periodic(Duration(milliseconds: (seconds * 1000).round()), (_) {
        if (!busy && !_refreshing) _refreshQuietly();
      });
    }
  }

  /// Runs the component's `on_activate`, unless a call is already in flight.
  Future<void> activate() async {
    if (busy) return;
    await _run(component['on_activate'], _scope);
  }

  /// Runs the component's `on_change` with [value] in scope as `value`, unless a call is
  /// already in flight.
  Future<void> change(dynamic value) async {
    if (busy) return;
    await _run(component['on_change'], {..._scope, 'value': value});
  }

  /// Whether a refresh is in flight. Refreshes don't set [busy], so the block stays usable.
  bool _refreshing = false;

  Future<void> _refreshQuietly() async {
    _refreshing = true;
    try {
      await _run(_block['on_mount'], _scope, quiet: true);
    } finally {
      _refreshing = false;
    }
  }

  /// Runs the component's action under [key], such as `on_next`, with [values] in scope,
  /// unless a call is already in flight.
  Future<void> act(String key, [Map<String, dynamic> values = const {}]) async {
    if (busy) return;
    await _run(component[key], {..._scope, ...values});
  }

  /// Runs [action]. A [quiet] run, a refresh, doesn't show as busy.
  Future<void> _run(dynamic action, Map<String, dynamic> scope, {bool quiet = false}) async {
    if (action is! Map || _disposed) return;

    final set = action['set'];
    if (set is Map) {
      for (final entry in set.entries) {
        state[entry.key.toString()] = evaluate(entry.value, scope);
      }
      _notify();
    }

    final procedure = action['call'];
    if (procedure is! String) return;

    if (!quiet) {
      busy = true;
      error = null;
      _notify();
    }
    try {
      final result = await caller(procedure, action.containsKey('arg') ? evaluate(action['arg'], scope) : null);
      if (_disposed) return;
      // A refresh that succeeds clears an earlier failure.
      if (quiet) {
        error = null;
      } else {
        busy = false;
      }
      await _run(action['on_result'], {...scope, 'result': result}, quiet: quiet);
    } catch (e) {
      if (_disposed) return;
      if (!quiet) busy = false;
      if (action['on_error'] is Map) {
        await _run(action['on_error'], {
          ...scope,
          'error': {'uri': errorUri(e)},
        }, quiet: quiet);
      } else {
        error = e;
      }
    }
    _notify();
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _refresh?.cancel();
    super.dispose();
  }
}

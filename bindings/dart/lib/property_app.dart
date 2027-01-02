import 'dart:async';

import 'runtime_session.dart';

/// Supplies authenticated calls to one device. Each must enforce a timeout.
typedef PropertyHost = ({
  Future<Object?> Function() capabilities,
  Future<Object?> Function() manifest,

  /// Calls a procedure encrypted with the keys from [keyExchange]. A null payload is empty.
  Future<Object?> Function(String keyExchange, String procedure, Object? payload) invoke,
});

sealed class PropertyAppState {
  const PropertyAppState();
}

final class PropertyLoading extends PropertyAppState {
  const PropertyLoading();
}

final class PropertyFailed extends PropertyAppState {
  const PropertyFailed();
}

final class PropertyConsent extends PropertyAppState {
  const PropertyConsent(this.capability, this.allow, {required this.writable});

  final String capability;

  /// Whether the app can change values or only read them.
  final bool writable;
  final void Function() allow;
}

final class PropertyReady extends PropertyAppState {
  const PropertyReady(this.tree, this.send);

  final Map<String, dynamic> tree;
  final void Function(Map<String, dynamic>) send;
}

/// Runs one property app until it fails or the host closes it. Access lasts that long.
final class PropertyApp {
  PropertyApp({required this.id, required RuntimeSession Function() open, required this.host, required this.onState}) {
    unawaited(_prepare(open));
  }

  final String id;
  final PropertyHost host;

  /// Called with each state. The first call can happen before the constructor returns.
  final void Function(PropertyAppState) onState;

  RuntimeSession? _session;
  late String _keyExchange;
  Timer? _timer;
  bool _active = true;

  /// Ends access and frees the session.
  void close() {
    _active = false;
    _timer?.cancel();
    _session?.dispose();
    _session = null;
  }

  void _fail() {
    if (!_active) return;
    close();
    onState(const PropertyFailed());
  }

  /// Null for an app that requires nothing.
  Future<Map<String, dynamic>?> _check() async {
    final capabilities = await host.capabilities();
    if (!_active) throw StateError('Closed');
    try {
      return _session!.send({'op': 'request_access', 'id': id, 'capabilities': capabilities})['access'];
    } catch (_) {
      _fail();
      rethrow;
    }
  }

  Future<Object?> _call(String procedure, Object? payload) async {
    await _check();
    if (!_active) throw StateError('Closed');
    return host.invoke(_keyExchange, procedure, payload);
  }

  Future<void> _prepare(RuntimeSession Function() open) async {
    onState(const PropertyLoading());
    try {
      _session = open();
      final access = await _check();
      if (access != null) _keyExchange = access['key_exchange'];
      final providers = access == null ? const [] : await _call(access['describe'], null);
      final bundle = await host.manifest();
      if (!_active) return;
      final loaded = _session!.send({'op': 'load_bundle', 'id': id, 'bundle': bundle, 'providers': providers});
      final routes = propertyRoutes(loaded, (_, route, payload) => _call(route, payload));
      if (access == null) return _start(routes);
      // Nothing is read until the user approves.
      onState(PropertyConsent(access['capability'], () => _start(routes), writable: loaded['writable']));
    } catch (_) {
      _fail();
    }
  }

  void _start(Map<String, Future<Object?> Function(Map<String, dynamic>?)> routes) {
    if (!_active || _timer != null) return;
    var waiting = 0;
    void send(Map<String, dynamic> command) {
      if (!_active) return;
      try {
        final response = _session!.send(command);
        if (response['properties_ready'] == true) waiting = 0;
        onState(response['properties_ready'] == true ? PropertyReady(response['tree'], send) : const PropertyLoading());
        for (final request in response['properties'] ?? const []) {
          completeProperty(request, routes).then(send);
        }
      } catch (_) {
        _fail();
      }
    }

    void poll() {
      // Short failures recover. After about 30 seconds without a full reading, let the user retry.
      if (waiting++ == 15) return _fail();
      for (final model in routes.keys) {
        send({'op': 'poll_property', 'model': model});
      }
    }

    if (routes.isEmpty) return send({'op': 'render'});
    _timer = Timer.periodic(const Duration(seconds: 2), (_) => poll());
    poll();
  }
}

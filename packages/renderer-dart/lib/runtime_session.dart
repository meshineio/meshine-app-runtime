import 'dart:convert';
import 'dart:ffi';

import 'package:ffi/ffi.dart';

/// A single Rust screen. The owner must dispose the session when it unmounts.
final class RuntimeSession {
  final Pointer<Void> Function() _create;
  final Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>) _send;
  final void Function(Pointer<Utf8>) _freeString;
  final void Function(Pointer<Void>) _free;
  late Pointer<Void> _handle;

  RuntimeSession(DynamicLibrary library)
    : _create = library.lookupFunction<Pointer<Void> Function(), Pointer<Void> Function()>('meshine_new'),
      _send = library
          .lookupFunction<
            Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>),
            Pointer<Utf8> Function(Pointer<Void>, Pointer<Utf8>)
          >('meshine_send'),
      _freeString = library.lookupFunction<Void Function(Pointer<Utf8>), void Function(Pointer<Utf8>)>(
        'meshine_free_string',
      ),
      _free = library.lookupFunction<Void Function(Pointer<Void>), void Function(Pointer<Void>)>('meshine_free') {
    _handle = _create();
  }

  Map<String, dynamic> send(Map<String, dynamic> command) {
    if (_handle == nullptr) throw StateError('Session disposed');
    final input = jsonEncode(command).toNativeUtf8();
    try {
      final result = _send(_handle, input);
      if (result == nullptr) throw StateError('Native command failed');
      try {
        final response = jsonDecode(result.toDartString()) as Map<String, dynamic>;
        if (response.containsKey('error')) throw StateError(response['error'] as String);
        return response;
      } finally {
        _freeString(result);
      }
    } finally {
      malloc.free(input);
    }
  }

  void dispose() {
    if (_handle == nullptr) return;
    _free(_handle);
    _handle = nullptr;
  }
}

import 'package:flutter/foundation.dart';

/// One procedure call the phone made, with what the fake desktop answered.
class CallRecord {
  CallRecord(this.procedure, this.arg, this.result, {this.error});

  final DateTime time = DateTime.now();
  final String procedure;
  final Object? arg;
  final Object? result;
  final String? error;
}

/// Answers the phone's procedure calls without a desktop, so apps can be tried in the
/// preview. It knows Remote Control's procedures and keeps their state, so a tap shows on the
/// next read. Any other procedure answers null. Every call is recorded in [calls].
class FakeDesktop extends ChangeNotifier {
  static const _prefix = 'com.deskconn.remotecontrol.';
  static const _tracks = [('Midnight City', 'M83'), ('Dreams', 'Fleetwood Mac'), ('Blue Monday', 'New Order')];

  bool locked = false;
  double brightness = 62;
  bool muted = false;
  bool playing = true;
  int track = 0;

  /// Calls so far, the newest last; the oldest drop off past 200.
  final List<CallRecord> calls = [];

  /// Waits a little before answering, as a real desktop would, so loading states show.
  Duration latency = const Duration(milliseconds: 150);

  bool _disposed = false;

  Future<dynamic> call(String procedure, Object? arg) async {
    await Future<void>.delayed(latency);
    // The preview closed while this call waited: nothing is listening any more.
    if (_disposed) throw StateError('the preview closed');
    Object? result;
    String? error;
    try {
      result = _answer(procedure, arg);
    } catch (e) {
      error = e.toString();
    }
    calls.add(CallRecord(procedure, arg, result, error: error));
    if (calls.length > 200) calls.removeAt(0);
    notifyListeners();
    if (error != null) throw StateError(error);
    return result;
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }

  void clearCalls() {
    calls.clear();
    notifyListeners();
  }

  /// Unlocks the screen, as the user would at the desktop, to try the lock again.
  void unlock() {
    locked = false;
    notifyListeners();
  }

  Object? _answer(String procedure, Object? arg) {
    if (!procedure.startsWith(_prefix)) return null;
    switch (procedure.substring(_prefix.length)) {
      case 'screen.lock':
        locked = true;
        return null;
      case 'screen.islocked':
        return locked;
      case 'screen.brightness.get':
        return brightness.round();
      case 'screen.brightness.set':
        if (arg is! num) throw ArgumentError('brightness must be a number, not $arg');
        brightness = arg.clamp(1, 100).roundToDouble();
        return brightness.round();
      case 'audio.ismuted':
        return muted;
      case 'audio.togglemute':
        muted = !muted;
        return muted;
      case 'audio.mute':
        muted = true;
        return null;
      case 'audio.unmute':
        muted = false;
        return null;
      case 'mpris.players':
        final (title, artist) = _tracks[track];
        return {
          'spotify': {
            'identity': 'Spotify',
            'title': title,
            'artist': artist,
            'playback_status': playing ? 'Playing' : 'Paused',
            'can_go_next': true,
            'can_go_previous': true,
            'can_play': true,
            'can_pause': true,
          },
        };
      case 'mpris.playpause':
        playing = !playing;
        return null;
      case 'mpris.next':
        track = (track + 1) % _tracks.length;
        return null;
      case 'mpris.previous':
        track = (track - 1) % _tracks.length;
        return null;
    }
    return null;
  }
}

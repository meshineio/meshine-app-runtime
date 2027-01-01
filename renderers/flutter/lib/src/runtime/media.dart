/// The player that media controls act on, from [players] by name as `mpris.players` returns
/// them: playing first, then paused, then one with a title or controls, and [preferred] (the
/// one last acted on) on a tie. Null when there are none.
({String name, Map<String, dynamic> info})? primaryPlayer(dynamic players, [dynamic preferred]) {
  if (players is! Map) return null;
  ({String name, Map<String, dynamic> info})? best;
  var bestScore = -1;
  for (final entry in players.entries) {
    final info = entry.value is Map ? (entry.value as Map).cast<String, dynamic>() : <String, dynamic>{};
    final status = info['playback_status']?.toString() ?? '';
    var score = 0;
    if (status == 'Playing') score += 100;
    if (status.isNotEmpty && status != 'Stopped') score += 40;
    if ((info['title']?.toString() ?? '').isNotEmpty) score += 30;
    if (['can_go_next', 'can_go_previous', 'can_play', 'can_pause'].any((key) => info[key] == true)) score += 10;
    if (score > bestScore || (score == bestScore && entry.key == preferred)) {
      best = (name: entry.key.toString(), info: info);
      bestScore = score;
    }
  }
  return best;
}

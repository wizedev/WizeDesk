import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flex_color_picker/flex_color_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter_hbb/common.dart';
import 'package:flutter_hbb/models/platform_model.dart';

String _label(String pt, String en) =>
    localeName.toLowerCase().startsWith('pt') ? pt : en;

class WizeDeskUpdateButton extends StatefulWidget {
  const WizeDeskUpdateButton({super.key});

  @override
  State<WizeDeskUpdateButton> createState() => _WizeDeskUpdateButtonState();
}

class _WizeDeskUpdateButtonState extends State<WizeDeskUpdateButton> {
  Timer? _poll;
  String _phase = 'idle';
  int _percent = 0;
  bool _openingInvite = false;

  bool get _busy =>
      _phase == 'checking' || _phase == 'downloading' || _phase == 'applying';

  bool get _ready =>
      _phase == 'ready' ||
      _phase == 'active-session' ||
      _phase == 'restart-error';

  bool get _needsInvite =>
      _phase == 'invite' || _phase == 'invalid-invite' || _phase == 'denied';

  @override
  void dispose() {
    _poll?.cancel();
    super.dispose();
  }

  Future<void> _start(String key, [String value = '']) async {
    setState(() =>
        _phase = key == 'wizedesk-restart-update' ? 'applying' : 'checking');
    try {
      await bind.mainSetCommon(key: key, value: value);
      if (!mounted) return;
      _poll?.cancel();
      _poll = Timer.periodic(
          const Duration(milliseconds: 350), (_) => _readStatus());
      _readStatus();
    } catch (_) {
      if (mounted) setState(() => _phase = 'error');
    }
  }

  void _readStatus() {
    if (!mounted) return;
    try {
      final event =
          jsonDecode(bind.mainGetCommonSync(key: 'wizedesk-update-status'));
      final phase = event['phase'] as String;
      if (phase == 'restarting') exit(0);
      setState(() {
        _phase = phase;
        _percent = event['percent'] as int;
      });
      if (!_busy) {
        _poll?.cancel();
        if (_phase == 'invite') unawaited(_showInvite());
      }
    } catch (_) {
      _poll?.cancel();
      setState(() => _phase = 'error');
    }
  }

  Future<void> _showInvite() async {
    if (_openingInvite) return;
    _openingInvite = true;
    final invite = await showDialog<String>(
      context: context,
      builder: (context) => const _UpdateInviteDialog(),
    );
    _openingInvite = false;
    if (mounted && invite != null && invite.isNotEmpty) {
      await _start('wizedesk-check-update', invite);
    }
  }

  @override
  Widget build(BuildContext context) {
    final label = _ready
        ? _label('Reiniciar e atualizar', 'Restart and update')
        : _needsInvite
            ? _label('Inserir convite', 'Enter invite')
            : translate('Update');
    final message = switch (_phase) {
      'checking' => _label('Verificando atualização…', 'Checking for updates…'),
      'downloading' => _label('Baixando $_percent%', 'Downloading $_percent%'),
      'applying' => _label('Preparando reinício…', 'Preparing to restart…'),
      'ready' => _label('Atualização pronta.', 'Update ready.'),
      'current' =>
        _label('Você já está na versão mais recente.', 'You are up to date.'),
      'active-session' => _label('Encerre as sessões para reiniciar.',
          'Close active sessions before restarting.'),
      'denied' ||
      'invalid-invite' =>
        _label('Convite inválido ou revogado.', 'Invalid or revoked invite.'),
      'unavailable' => _label('Atualização disponível no WizeDesk portátil.',
          'Updates are available in the portable WizeDesk.'),
      'error' => _label('Falha ao baixar ou verificar a atualização.',
          'Could not download or verify the update.'),
      'restart-error' => _label('Falha ao preparar a reinicialização.',
          'Could not prepare to restart.'),
      _ => null,
    };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        OutlinedButton.icon(
          icon: Icon(
              _ready ? Icons.restart_alt : Icons.system_update_alt_outlined,
              size: 18),
          label: Text(label),
          onPressed: _busy
              ? null
              : _ready
                  ? () => _start('wizedesk-restart-update')
                  : _needsInvite
                      ? _showInvite
                      : () => _start('wizedesk-check-update'),
        ),
        if (_busy)
          LinearProgressIndicator(
              value: _phase == 'downloading' ? _percent / 100 : null),
        if (message != null)
          Text(message, style: Theme.of(context).textTheme.bodySmall),
      ],
    );
  }
}

class _UpdateInviteDialog extends StatefulWidget {
  const _UpdateInviteDialog();

  @override
  State<_UpdateInviteDialog> createState() => _UpdateInviteDialogState();
}

class _UpdateInviteDialogState extends State<_UpdateInviteDialog> {
  final _controller = TextEditingController();

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
        title: Text(_label('Convite de atualização', 'Update invite')),
        content: TextField(
          controller: _controller,
          autofocus: true,
          obscureText: true,
          enableSuggestions: false,
          autocorrect: false,
          decoration: InputDecoration(
            labelText:
                _label('Cole seu código de convite', 'Paste your invite code'),
          ),
          onSubmitted: (value) => Navigator.of(context).pop(value.trim()),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(translate('Cancel')),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(_controller.text.trim()),
            child: Text(translate('Update')),
          ),
        ],
      );
}

String get wizeDeskAdvancedAccessLabel =>
    _label('Acesso avançado', 'Advanced access');
String get wizeDeskAdvancedAccessPendingLabel => _label(
    'Aguardando o aceite do Host e a liberação do controle.',
    'Waiting for host approval and remote control permission.');
String get wizeDeskAdvancedAccessPeerRequestedLabel => _label(
    'O visitante solicitou acesso avançado.',
    'The viewer requested advanced access.');

Future<bool> confirmWizeDeskAdvancedAccess(BuildContext context) async {
  return await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: Text(wizeDeskAdvancedAccessLabel),
          content: Text(_label(
            'Com a autorização dos dois lados, esta sessão poderá reiniciar o computador remoto, bloquear a entrada do Host e ativar o modo de privacidade.',
            'When both sides agree, this session can restart the remote computer, block host input, and enable privacy mode.',
          )),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: Text(translate('Cancel')),
            ),
            FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(translate('Enable')),
            ),
          ],
        ),
      ) ??
      false;
}

class _PointerShape {
  const _PointerShape(this.id, this.outline, this.details);

  final int id;
  final Path outline;
  final List<Path> details;

  String get name => switch (id) {
        3 => _label('Arredondada', 'Rounded'),
        2 => _label('Mão', 'Hand'),
        4 => _label('Angular', 'Angular'),
        _ => _label('Clássica', 'Classic'),
      };

  static Path pathFrom(List<dynamic> commands, {bool closed = false}) {
    final path = Path();
    for (final (index, command) in commands.indexed) {
      final coordinates = (command as List<dynamic>)
          .map((value) => (value as num).toDouble())
          .toList();
      switch (coordinates.length) {
        case 2:
          if (index == 0) {
            path.moveTo(coordinates[0], coordinates[1]);
          } else {
            path.lineTo(coordinates[0], coordinates[1]);
          }
        case 6:
          path.cubicTo(coordinates[0], coordinates[1], coordinates[2],
              coordinates[3], coordinates[4], coordinates[5]);
      }
    }
    if (closed) path.close();
    return path;
  }

  factory _PointerShape.fromJson(Map<String, dynamic> json) {
    return _PointerShape(
      json['id'] as int,
      pathFrom(json['outline'] as List<dynamic>, closed: true),
      (json['details'] as List<dynamic>)
          .map((path) => pathFrom(path as List<dynamic>))
          .toList(),
    );
  }
}

final _pointerShapes = _loadPointerShapes();

List<_PointerShape> _loadPointerShapes() {
  final raw = bind.mainGetCommonSync(key: 'wizedesk-pointer-shapes');
  if (raw.isEmpty) return const [];
  return (jsonDecode(raw) as List<dynamic>)
      .map((shape) => _PointerShape.fromJson(shape as Map<String, dynamic>))
      .toList();
}

const _pointerCyan = Color(0xff00d9ff);
const _pointerShapeKey = 'wizedesk-pointer-style';
const _pointerGradientKey = 'wizedesk-pointer-gradient';

class _PointerPreference {
  const _PointerPreference(this.shape, this.start, this.end);

  final _PointerShape shape;
  final Color start;
  final Color end;

  factory _PointerPreference.load() {
    final id = int.tryParse(bind.mainGetLocalOption(key: _pointerShapeKey));
    final shape = _pointerShapes.firstWhere((shape) => shape.id == id,
        orElse: () => _pointerShapes.first);
    final colors = bind.mainGetLocalOption(key: _pointerGradientKey).split(':');
    Color parse(int index) {
      final value =
          index < colors.length ? int.tryParse(colors[index], radix: 16) : null;
      return value == null ? _pointerCyan : Color(value | 0xff000000);
    }

    return _PointerPreference(shape, parse(0), parse(1));
  }
}

final _pointerPreference = ValueNotifier(_PointerPreference.load());

class WizeDeskPointerStyle extends StatelessWidget {
  const WizeDeskPointerStyle({super.key, this.toolbarColor});

  final Color? toolbarColor;

  @override
  Widget build(BuildContext context) {
    if (_pointerShapes.isEmpty) return const SizedBox.shrink();
    final title = _label('Estilo do ponteiro', 'Pointer style');
    return ValueListenableBuilder(
      valueListenable: _pointerPreference,
      builder: (context, current, _) => PopupMenuButton<int>(
        tooltip: title,
        initialValue: current.shape.id,
        onSelected: (id) async {
          if (id == -1) {
            await _editGradient(context, current);
            return;
          }
          await bind.mainSetLocalOption(key: _pointerShapeKey, value: '$id');
          _pointerPreference.value = _PointerPreference.load();
        },
        itemBuilder: (context) => [
          for (final shape in _pointerShapes)
            CheckedPopupMenuItem<int>(
              value: shape.id,
              checked: shape.id == current.shape.id,
              child: Row(
                children: [
                  _PointerPreview(shape, current.start, current.end),
                  const SizedBox(width: 8),
                  Text(shape.name),
                ],
              ),
            ),
          const PopupMenuDivider(),
          PopupMenuItem<int>(
            value: -1,
            child: Text(_label('Cores do degradê', 'Gradient colors')),
          ),
        ],
        child: toolbarColor == null
            ? ListTile(
                dense: true,
                contentPadding: EdgeInsets.zero,
                leading:
                    _PointerPreview(current.shape, current.start, current.end),
                title: Text(title),
                subtitle: Text(current.shape.name),
                trailing: const Icon(Icons.arrow_drop_down),
              )
            : Ink(
                width: 30,
                height: 30,
                decoration: BoxDecoration(
                  color: toolbarColor,
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Center(
                  child: _PointerPreview(
                      current.shape, current.start, current.end),
                ),
              ),
      ),
    );
  }

  Future<void> _editGradient(
      BuildContext context, _PointerPreference current) async {
    var start = current.start;
    var end = current.end;
    final saved = await showDialog<(Color, Color)>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, setState) {
          Future<void> pick(bool first) async {
            final color = await showColorPickerDialog(
              context,
              first ? start : end,
              pickersEnabled: const {ColorPickerType.wheel: true},
              showColorCode: true,
            );
            if (!context.mounted) return;
            setState(() {
              if (first) {
                start = color;
              } else {
                end = color;
              }
            });
          }

          return AlertDialog(
            title: Text(_label('Cores do degradê', 'Gradient colors')),
            content: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                _PointerPreview(current.shape, start, end, size: 70),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    TextButton.icon(
                      onPressed: () => pick(true),
                      icon: Icon(Icons.circle, color: start),
                      label: Text(_label('Início', 'Start')),
                    ),
                    TextButton.icon(
                      onPressed: () => pick(false),
                      icon: Icon(Icons.circle, color: end),
                      label: Text(_label('Fim', 'End')),
                    ),
                  ],
                ),
              ],
            ),
            actions: [
              TextButton(
                onPressed: () => setState(() {
                  start = _pointerCyan;
                  end = _pointerCyan;
                }),
                child: Text(_label('Restaurar ciano', 'Reset to cyan')),
              ),
              TextButton(
                onPressed: () => Navigator.of(context).pop(),
                child: Text(translate('Cancel')),
              ),
              FilledButton(
                onPressed: () => Navigator.of(context).pop((start, end)),
                child: Text(translate('OK')),
              ),
            ],
          );
        },
      ),
    );
    if (saved == null) return;
    await bind.mainSetLocalOption(
        key: _pointerGradientKey,
        value:
            '${saved.$1.value.toRadixString(16)}:${saved.$2.value.toRadixString(16)}');
    _pointerPreference.value = _PointerPreference.load();
  }
}

class _PointerPreview extends StatelessWidget {
  const _PointerPreview(this.shape, this.start, this.end, {this.size = 22});

  final _PointerShape shape;
  final Color start;
  final Color end;
  final double size;

  @override
  Widget build(BuildContext context) => CustomPaint(
      size: Size.square(size), painter: _PointerPainter(shape, start, end));
}

class _PointerPainter extends CustomPainter {
  const _PointerPainter(this.shape, this.start, this.end);
  final _PointerShape shape;
  final Color start;
  final Color end;

  @override
  void paint(Canvas canvas, Size size) {
    final bounds = shape.outline.getBounds();
    final scale =
        (size.shortestSide - 3) / math.max(bounds.width, bounds.height);
    canvas.save();
    canvas.translate(size.width / 2 - bounds.center.dx * scale,
        size.height / 2 - bounds.center.dy * scale);
    canvas.scale(scale);
    canvas.drawPath(
        shape.outline,
        Paint()
          ..shader = ui.Gradient.linear(
              bounds.topLeft, bounds.bottomRight, [start, end]));
    final stroke = Paint()
      ..color = Colors.black
      ..style = PaintingStyle.stroke
      ..strokeWidth = 1
      ..strokeJoin = shape.id == 4 ? StrokeJoin.miter : StrokeJoin.round;
    canvas.drawPath(shape.outline, stroke);
    for (final detail in shape.details) {
      canvas.drawPath(detail, stroke);
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(_PointerPainter oldDelegate) =>
      shape != oldDelegate.shape ||
      start != oldDelegate.start ||
      end != oldDelegate.end;
}

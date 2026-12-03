import 'dart:async';
import 'dart:convert';
import 'dart:io';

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

class WizeDeskPointerStyle extends StatefulWidget {
  const WizeDeskPointerStyle({super.key});

  @override
  State<WizeDeskPointerStyle> createState() => _WizeDeskPointerStyleState();
}

class _WizeDeskPointerStyleState extends State<WizeDeskPointerStyle> {
  static const _key = 'wizedesk-pointer-style';
  late int _style;

  @override
  void initState() {
    super.initState();
    final saved = int.tryParse(bind.mainGetLocalOption(key: _key)) ?? 0;
    _style = saved >= 0 && saved < 5 ? saved : 0;
  }

  @override
  Widget build(BuildContext context) {
    final styles = [
      (Icons.arrow_outward, _label('Clássica', 'Classic')),
      (Icons.architecture, 'Pixel'),
      (Icons.touch_app_outlined, _label('Mão', 'Hand')),
      (Icons.navigation_outlined, _label('Triângulo', 'Triangle')),
      (Icons.near_me_outlined, 'Diagonal'),
    ];
    return PopupMenuButton<int>(
      tooltip: _label('Estilo do ponteiro', 'Pointer style'),
      initialValue: _style,
      onSelected: (index) async {
        await bind.mainSetLocalOption(key: _key, value: '$index');
        if (mounted) setState(() => _style = index);
      },
      itemBuilder: (context) => [
        for (var index = 0; index < styles.length; index++)
          CheckedPopupMenuItem<int>(
            value: index,
            checked: index == _style,
            child: Text(styles[index].$2),
          ),
      ],
      child: ListTile(
        dense: true,
        contentPadding: EdgeInsets.zero,
        leading: Icon(styles[_style].$1, color: const Color(0xff00d9ff)),
        title: Text(_label('Estilo do ponteiro', 'Pointer style')),
        subtitle: Text(styles[_style].$2),
        trailing: const Icon(Icons.arrow_drop_down),
      ),
    );
  }
}

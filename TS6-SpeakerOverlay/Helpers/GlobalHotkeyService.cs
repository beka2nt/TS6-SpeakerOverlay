using System;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;
using TS6_SpeakerOverlay.Services;

namespace TS6_SpeakerOverlay.Helpers
{
    internal sealed class GlobalHotkeyService : IDisposable
    {
        private const int WmHotkey = 0x0312;
        private const uint ModAlt = 0x0001;
        private const uint ModControl = 0x0002;
        private const uint ModNoRepeat = 0x4000;
        private const int ToggleLockHotkeyId = 0x5453;
        private const int ToggleVisibilityHotkeyId = 0x5454;
        private const uint VkL = 0x4C;
        private const uint VkH = 0x48;

        private readonly Window _window;
        private readonly Action _onToggleLock;
        private readonly Action _onToggleVisibility;
        private HwndSource? _source;
        private bool _registered;
        private bool _disposed;

        internal bool IsRegistered => _registered;

        internal GlobalHotkeyService(Window window, Action onToggleLock, Action onToggleVisibility)
        {
            _window = window;
            _onToggleLock = onToggleLock;
            _onToggleVisibility = onToggleVisibility;
        }

        internal bool SetEnabled(bool enabled)
        {
            if (_disposed) return false;
            if (!enabled)
            {
                Unregister();
                return true;
            }
            return Register();
        }

        private bool Register()
        {
            if (_registered) return true;
            IntPtr handle = new WindowInteropHelper(_window).Handle;
            if (handle == IntPtr.Zero) return false;

            _source ??= HwndSource.FromHwnd(handle);
            if (_source == null) return false;

            uint modifiers = ModControl | ModAlt | ModNoRepeat;
            bool lockOk = RegisterHotKey(handle, ToggleLockHotkeyId, modifiers, VkL);
            bool visOk = RegisterHotKey(handle, ToggleVisibilityHotkeyId, modifiers, VkH);
            if (!lockOk || !visOk)
            {
                if (lockOk) UnregisterHotKey(handle, ToggleLockHotkeyId);
                if (visOk) UnregisterHotKey(handle, ToggleVisibilityHotkeyId);
                AppLogger.Warning($"Unable to register global hotkeys (Ctrl+Alt+L={lockOk}, Ctrl+Alt+H={visOk}). Another application may already use them.");
                return false;
            }

            _source.AddHook(WndProc);
            _registered = true;
            AppLogger.Info("Global hotkeys registered (Ctrl+Alt+L lock toggle, Ctrl+Alt+H visibility toggle).");
            return true;
        }

        private void Unregister()
        {
            if (!_registered) return;
            IntPtr handle = new WindowInteropHelper(_window).Handle;
            if (handle != IntPtr.Zero)
            {
                UnregisterHotKey(handle, ToggleLockHotkeyId);
                UnregisterHotKey(handle, ToggleVisibilityHotkeyId);
            }
            _source?.RemoveHook(WndProc);
            _registered = false;
        }

        private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled)
        {
            if (msg != WmHotkey) return IntPtr.Zero;
            int id = wParam.ToInt32();
            if (id == ToggleLockHotkeyId)
            {
                _onToggleLock();
                handled = true;
            }
            else if (id == ToggleVisibilityHotkeyId)
            {
                _onToggleVisibility();
                handled = true;
            }
            return IntPtr.Zero;
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            Unregister();
            _source = null;
        }

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool RegisterHotKey(IntPtr hWnd, int id, uint fsModifiers, uint vk);

        [DllImport("user32.dll", SetLastError = true)]
        [return: MarshalAs(UnmanagedType.Bool)]
        private static extern bool UnregisterHotKey(IntPtr hWnd, int id);
    }
}

using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Threading;
using System.Threading.Tasks;

namespace TS6_SpeakerOverlay.Models
{
    public partial class User : ObservableObject
    {
        private static readonly string[] NamePalette =
        [
            "#EB459E", "#F1C40F", "#E91E63", "#9B59B6",
            "#3498DB", "#1ABC9C", "#E67E22", "#E74C3C"
        ];

        [ObservableProperty] 
        [NotifyPropertyChangedFor(nameof(Initials))] // 名字变了，首字母也要变
        [NotifyPropertyChangedFor(nameof(NameColor))]
        private string _name = string.Empty;

        [ObservableProperty] private bool _isTalking;
        [ObservableProperty] private bool _isTalkerVisible;
        private readonly object _talkDelaySync = new();
        private CancellationTokenSource? _talkVisibilityDelay;

        partial void OnIsTalkingChanging(bool value)
        {
            if (!value) return;

            CancellationTokenSource? previous;
            lock (_talkDelaySync)
            {
                previous = _talkVisibilityDelay;
                _talkVisibilityDelay = null;
            }
            previous?.Cancel();
            IsTalkerVisible = true;
        }

        partial void OnIsTalkingChanged(bool value)
        {
            LastTalkTime = value ? DateTime.UtcNow : LastTalkTime;
            if (value) return;

            var delay = new CancellationTokenSource();
            CancellationTokenSource? previous;
            lock (_talkDelaySync)
            {
                previous = _talkVisibilityDelay;
                _talkVisibilityDelay = delay;
            }
            previous?.Cancel();
            _ = HideAfterSpeechAsync(delay);
        }

        private async Task HideAfterSpeechAsync(CancellationTokenSource delay)
        {
            try
            {
                await Task.Delay(260, delay.Token);
                if (!IsTalking && !delay.IsCancellationRequested) IsTalkerVisible = false;
            }
            catch (OperationCanceledException)
            {
                // 说话在淡出期间恢复时，保留当前成员并反向渐亮。
            }
            finally
            {
                lock (_talkDelaySync)
                {
                    if (ReferenceEquals(_talkVisibilityDelay, delay)) _talkVisibilityDelay = null;
                }
                delay.Dispose();
            }
        }
        [ObservableProperty] private string _clientUniqueIdentifier = string.Empty;
        [ObservableProperty] private string _serverAvatarPath = string.Empty;

        internal static string ColorForHash(int hash) => NamePalette[(uint)hash % (uint)NamePalette.Length];

        public string NameColor => string.IsNullOrEmpty(Name) ? "#72767d" : ColorForHash(Name.GetHashCode());

        // [新增] 获取名字首字母 (用于无头像时显示)
        public string Initials 
        {
            get 
            {
                if (string.IsNullOrEmpty(Name)) return "?";
                // 取前1-2个字符，转大写
                return Name.Length > 1 
                    ? Name.Substring(0, 1).ToUpper() 
                    : Name.ToUpper();
            }
        }

        [ObservableProperty] private bool _isInputMuted;
        [ObservableProperty] private bool _isOutputMuted;
        [ObservableProperty] private bool _isAway;

        [ObservableProperty] private int _clientId;
        [ObservableProperty] private string _channelId = string.Empty;

        public DateTime LastTalkTime { get; set; } = DateTime.MinValue;
    }
}

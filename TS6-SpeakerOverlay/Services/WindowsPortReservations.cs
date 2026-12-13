using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.NetworkInformation;

namespace TS6_SpeakerOverlay.Services;

// The connection manager serializes calls. Cache the tables, never the listener state.
internal sealed class WindowsPortReservations
{
    private string _ipv4 = "", _ipv6 = "";
    private long _expires;

    internal async Task<string?> InspectAsync(int port, CancellationToken token)
    {
        if (Environment.TickCount64 >= _expires)
        {
            var tables = await Task.WhenAll(ReadTableAsync("ipv4", token), ReadTableAsync("ipv6", token))
                .ConfigureAwait(false);
            _ipv4 = tables[0];
            _ipv6 = tables[1];
            _expires = Environment.TickCount64 + 30000;
        }

        bool v4 = Contains(_ipv4, port);
        bool v6 = Contains(_ipv6, port);
        if (!v4 && !v6) return null;

        // An explicit manual connection may still reach an existing listener, even
        // when automatic ownership inspection is unavailable.
        try
        {
            if (IPGlobalProperties.GetIPGlobalProperties().GetActiveTcpListeners().Any(endpoint =>
                endpoint.Port == port && (IPAddress.IsLoopback(endpoint.Address)
                    || endpoint.Address.Equals(IPAddress.Any) || endpoint.Address.Equals(IPAddress.IPv6Any))))
                return null;
        }
        catch (NetworkInformationException) { return null; }
        return v4 && v6 ? "IPv4 / IPv6" : v4 ? "IPv4" : "IPv6";
    }

    internal static bool Contains(string table, int port)
    {
        using var lines = new StringReader(table);
        while (lines.ReadLine() is { } line)
        {
            var fields = line.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            if (fields.Length is not (2 or 3) || (fields.Length == 3 && fields[2] != "*")) continue;
            if (int.TryParse(fields[0], out int start) && int.TryParse(fields[1], out int end)
                && start > 0 && start <= port && port <= end && end <= 65535)
                return true;
        }
        return false;
    }

    private static async Task<string> ReadTableAsync(string family, CancellationToken token)
    {
        using var process = new Process
        {
            StartInfo = new ProcessStartInfo
            {
                FileName = Path.Combine(Environment.SystemDirectory, "netsh.exe"),
                ArgumentList = { "interface", family, "show", "excludedportrange", "protocol=tcp", "store=active" },
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true
            }
        };
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(token);
        deadline.CancelAfter(TimeSpan.FromSeconds(3));
        try
        {
            if (!process.Start()) return "";
            var output = process.StandardOutput.ReadToEndAsync(deadline.Token);
            await process.WaitForExitAsync(deadline.Token).ConfigureAwait(false);
            string table = await output.ConfigureAwait(false);
            return process.ExitCode == 0 ? table : "";
        }
        catch (OperationCanceledException)
        {
            try { process.Kill(); }
            catch (Exception error) when (error is InvalidOperationException or Win32Exception) { }
            token.ThrowIfCancellationRequested();
            return "";
        }
        catch (Exception error) when (error is Win32Exception or IOException or InvalidOperationException or UnauthorizedAccessException)
        {
            return "";
        }
    }
}

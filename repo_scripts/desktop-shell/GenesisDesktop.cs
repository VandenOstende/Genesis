/* SPDX-License-Identifier: AGPL-3.0-only */
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

internal sealed class GenesisOptions
{
    internal string Root, Runtime, Schema, Saves, Profile, Host;
    internal int Port, GamePort;
    internal bool Verify;
    internal string Fixture;
    internal string Origin { get { return "http://" + Host + ":" + Port; } }
    internal string GameOrigin { get { return "http://" + Host + ":" + GamePort; } }
    static string Env(string key, string fallback)
    {
        string value = Environment.GetEnvironmentVariable(key);
        return String.IsNullOrEmpty(value) ? fallback : value;
    }
    // Savegames and preferences belong to the Windows user, never to the source checkout.
    static string UserData()
    {
        string documents = Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
        if (String.IsNullOrEmpty(documents)) documents = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Documents");
        return Path.Combine(documents, "Genesis");
    }
    static bool IsInside(string full, string parent)
    {
        return Path.GetFullPath(full).StartsWith(Path.GetFullPath(parent).TrimEnd(Path.DirectorySeparatorChar) + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase);
    }
    internal static GenesisOptions Parse(string[] argv)
    {
        var o = new GenesisOptions();
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        for (int i = 0; i < argv.Length; i++)
        {
            if (argv[i] == "--verify") { o.Verify = true; continue; }
            if (!new [] {"--root", "--runtime", "--schema", "--host", "--port", "--game-port", "--saves", "--profile", "--fixture"}.Contains(argv[i]) || i + 1 >= argv.Length) throw new ArgumentException("Unknown or incomplete Genesis option: " + argv[i]);
            values.Add(argv[i], argv[++i]);
        }
        Func<string, string, string> option = (k, d) => values.ContainsKey(k) ? values[k] : d;
        o.Root = Path.GetFullPath(option("--root", Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "..", ".."))).TrimEnd(Path.DirectorySeparatorChar);
        string selectedRuntime = option("--runtime", Env("GENESIS_RUNTIME", null));
        if (String.IsNullOrEmpty(selectedRuntime)) throw new ArgumentException("Start Genesis with its Latest launcher, or specify the verified --runtime.");
        o.Runtime = Path.GetFullPath(selectedRuntime);
        o.Schema = option("--schema", Env("GENESIS_SAVE_SCHEMA", "genesis-save-schema-14-streets-and-transit"));
        o.Host = option("--host", Env("GENESIS_MANAGER_HOST", "127.0.0.18"));
        o.Port = Int32.Parse(option("--port", Env("GENESIS_MANAGER_PORT", "1261")));
        o.GamePort = Int32.Parse(option("--game-port", Env("GENESIS_GAME_PORT", "1260")));
        o.Saves = Path.GetFullPath(option("--saves", Env("GENESIS_MANAGED_SAVES", Path.Combine(UserData(), "Saves"))));
        o.Profile = Path.GetFullPath(option("--profile", Path.Combine(UserData(), "Settings")));
        if (!System.Text.RegularExpressions.Regex.IsMatch(o.Host, @"^127\.0\.0\.[1-9][0-9]{0,2}$") || Int32.Parse(o.Host.Split('.').Last()) > 254 || o.Port <= 1024 || o.Port >= 65536 || o.GamePort <= 1024 || o.GamePort >= 65536 || o.Port == o.GamePort || o.Port == 9999 || o.GamePort == 9999)
            throw new ArgumentException("Invalid local manager address.");
        if (!File.Exists(Path.Combine(o.Root, "repo_scripts", "city-manager", "manager.js")) || !File.Exists(Path.Combine(o.Runtime, "genesis.exe")) || !File.Exists(Path.Combine(o.Runtime, "cb_browser_ui", "dist", "index.html")))
            throw new FileNotFoundException("Genesis simulation or main menu build is missing.");
        if (o.Verify)
        {
            o.Fixture = Path.GetFullPath(option("--fixture", ""));
            string scratch = Path.Combine(o.Root, "target", "genesis-desktop-shell");
            if (!values.ContainsKey("--fixture") || !values.ContainsKey("--saves") || !values.ContainsKey("--profile") || !IsInside(o.Fixture, scratch) || !IsInside(o.Saves, o.Fixture) || !IsInside(o.Profile, o.Fixture) || o.Host != "127.0.0.69" || o.Port != 12779 || o.GamePort != 12778 || Directory.Exists(o.Fixture))
                throw new ArgumentException("Verification requires a new isolated fixture, save and WebView2 profile, and dedicated loopback address.");
            Directory.CreateDirectory(o.Fixture);
        }
        return o;
    }
}
internal static class Program
{
    [STAThread]
    static int Main(string[] args)
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        try {
            var o = GenesisOptions.Parse(args);
            bool first;
            using (var mutex = new Mutex(true, "Local\\GenesisDesktop_" + o.Host.Replace('.', '_') + "_" + o.Port, out first))
            {
                if (!first) { MessageBox.Show("Genesis is already open for this local game session.", "Genesis", MessageBoxButtons.OK, MessageBoxIcon.Information); return 1; }
                using (var window = new GenesisWindow(o)) { Application.Run(window); return window.ExitCode; }
            }
        } catch (Exception ex) { MessageBox.Show(ex.Message, "Genesis", MessageBoxButtons.OK, MessageBoxIcon.Error); return 1; }
    }
}

internal sealed class GenesisWindow : Form
{
    readonly GenesisOptions o;
    readonly WebView2 view = new WebView2();
    readonly Label loading = new Label();
    readonly Panel splash = new Panel();
    readonly PictureBox banner = new PictureBox();
    readonly HttpClient http = new HttpClient(new HttpClientHandler { UseProxy = false, AllowAutoRedirect = false });
    readonly JavaScriptSerializer json = new JavaScriptSerializer();
    Process manager;
    bool closedConfirmed, canClose, closePending, initialized, verifying;
    bool fullscreen;
    Rectangle windowedBounds;
    FormWindowState windowedState=FormWindowState.Normal;
    DateTime lastFullscreenToggle=DateTime.MinValue;
    string FullscreenPreferencePath { get { return Path.Combine(o.Profile, "genesis-window.json"); } }
    CoreWebView2Frame frame;
    internal int ExitCode = 0;
    string LogPath { get { return Path.Combine(o.Verify ? o.Fixture : o.Profile, "Genesis-desktop.log"); } }
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern int SetProcessDPIAware();

    public GenesisWindow(GenesisOptions options)
    {
        o = options;
        SetProcessDPIAware();
        Text = "Genesis";
        KeyPreview = true;
        StartPosition = FormStartPosition.CenterScreen;
        var area = Screen.PrimaryScreen.WorkingArea;
        ClientSize = new Size(Math.Min(1500, area.Width - 48), Math.Min(900, area.Height - 70));
        MinimumSize = SizeFromClientSize(new Size(360, 440));
        BackColor = Color.FromArgb(0, 33, 46); // edge colour of the Genesis banner
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        loading.Text = "Starting Genesis…";
        loading.Font = new Font("Segoe UI", 18, FontStyle.Regular);
        loading.ForeColor = Color.FromArgb(239, 210, 142);
        loading.BackColor = BackColor;
        loading.Dock = DockStyle.Bottom;
        loading.TextAlign = ContentAlignment.MiddleCenter;
        using (var stream = typeof(GenesisWindow).Assembly.GetManifestResourceStream("Genesis.Banner.png"))
        using (var image = Image.FromStream(stream)) banner.Image = new Bitmap(image);
        banner.SizeMode = PictureBoxSizeMode.Zoom;
        banner.Dock = DockStyle.Fill;
        splash.BackColor = BackColor;
        splash.Dock = DockStyle.Fill;
        splash.Resize += delegate { loading.Height = Math.Max(90, splash.ClientSize.Height / 4); };
        splash.Controls.Add(banner); splash.Controls.Add(loading);
        view.Dock = DockStyle.Fill;
        view.Visible = false;
        Controls.Add(view); Controls.Add(splash); splash.BringToFront();
        Directory.CreateDirectory(o.Profile);
        http.Timeout = TimeSpan.FromSeconds(2);
        Load += delegate { SetFullscreen(ReadFullscreenPreference(),false); };
        Shown += async delegate { await BootAsync(); };
        Deactivate += async delegate { await NotifyHostDeactivatedAsync(); };
        view.LostFocus += async delegate { await NotifyHostDeactivatedAsync(); };
        FormClosing += OnClosing;
    }
    void Log(string value)
    {
        try { File.AppendAllText(LogPath, DateTime.UtcNow.ToString("o") + " " + value + Environment.NewLine); } catch { }
    }

    bool ReadFullscreenPreference()
    {
        try {
            if (File.Exists(FullscreenPreferencePath)) {
                var value=json.Deserialize<Dictionary<string,object>>(File.ReadAllText(FullscreenPreferencePath));
                object entry;
                if (value!=null && value.TryGetValue("fullscreen",out entry) && entry is bool) return (bool)entry;
            }
        } catch (Exception ex) { Log("Window preference read error " + ex.Message); }
        return true; // First launch is fullscreen. F11 remembers the explicit choice.
    }
    void SaveFullscreenPreference()
    {
        try {
            var temp = FullscreenPreferencePath + "." + Guid.NewGuid().ToString("N") + ".tmp";
            File.WriteAllText(temp,json.Serialize(new Dictionary<string,object>{{"fullscreen",fullscreen}}));
            if (File.Exists(FullscreenPreferencePath)) File.Replace(temp,FullscreenPreferencePath,null);
            else File.Move(temp,FullscreenPreferencePath);
        } catch (Exception ex) { Log("Window preference write error " + ex.Message); }
    }
    void SetFullscreen(bool enable,bool persist)
    {
        if (fullscreen==enable) return;
        SuspendLayout();
        try {
            if (enable) {
                // Capture the monitor that owns this window before changing borders/state.
                Screen monitor=Screen.FromControl(this);
                windowedState = WindowState==FormWindowState.Maximized ? FormWindowState.Maximized : FormWindowState.Normal;
                windowedBounds = WindowState==FormWindowState.Normal ? Bounds : RestoreBounds;
                WindowState=FormWindowState.Normal;
                FormBorderStyle=FormBorderStyle.None;
                Bounds=monitor.Bounds;
            } else {
                WindowState=FormWindowState.Normal;
                FormBorderStyle=FormBorderStyle.Sizable;
                if (windowedBounds.Width>0 && windowedBounds.Height>0) Bounds=windowedBounds;
                WindowState=windowedState;
            }
            fullscreen=enable;
            if(persist) SaveFullscreenPreference();
            PublishWindowState();
            Log("WINDOW MODE "+(fullscreen?"Fullscreen":"Windowed")+" bounds="+Bounds+" state="+WindowState);
        } finally { ResumeLayout(true); }
    }

    void PublishWindowState()
    {
        if(!initialized || view.CoreWebView2==null || !IsSameOrigin(view.CoreWebView2.Source,o.Origin)) return;
        try { view.CoreWebView2.PostWebMessageAsJson(json.Serialize(new Dictionary<string,object>{{"channel","genesis-window-v1"},{"type","state"},{"fullscreen",fullscreen}})); }
        catch(Exception ex) { Log("Window state notification: "+ex.Message); }
    }
    void HandleManagerWindowRequest(CoreWebView2WebMessageReceivedEventArgs message)
    {
        // Only exact loopback manager, NOT child frame, may set preference.
        if(!IsSameOrigin(message.Source,o.Origin)) return;
        try {
            var value=json.Deserialize<Dictionary<string,object>>(message.WebMessageAsJson);
            object channel,type,mode;
            if(value==null || !value.TryGetValue("channel",out channel) || !(channel is string) || (string)channel!="genesis-window-v1" || !value.TryGetValue("type",out type) || !(type is string)) return;
            if((string)type=="get") { PublishWindowState(); return; }
            if((string)type=="set" && value.TryGetValue("fullscreen",out mode) && mode is bool) {
                bool desired=(bool)mode;
                if(desired==fullscreen) { SaveFullscreenPreference(); PublishWindowState(); }
                else SetFullscreen(desired,true);
            }
        } catch { /* malformed or unknown web messages have no effect */ }
    }

    void ToggleFullscreen()
    {
        // Form command keys and WebView2 events can encounter the same press.
        // Consume a duplicate rather than immediately toggling back.
        var now=DateTime.UtcNow;
        if ((now-lastFullscreenToggle).TotalMilliseconds<300) return;
        lastFullscreenToggle=now;
        SetFullscreen(!fullscreen,true);
    }
    protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
    {
        if(keyData==Keys.F11) { ToggleFullscreen(); return true; }
        return base.ProcessCmdKey(ref msg,keyData);
    }
    async Task NotifyHostDeactivatedAsync()
    {
        if(!initialized || view.CoreWebView2==null || !IsSameOrigin(view.CoreWebView2.Source,o.Origin)) return;
        try {
            // The trusted top-level manager forwards this to its exact loopback
            // game frame. Never send input/focus state to an external document.
            await Script("window.dispatchEvent(new Event('genesis-host-deactivated'));true");
            Log("HOST DEACTIVATED forwarded");
        } catch (Exception ex) { Log("Host deactivation notification: "+ex.Message); }
    }
    static string ReadWebMessage(CoreWebView2WebMessageReceivedEventArgs e)
    {
        try { return e.TryGetWebMessageAsString(); } catch { return null; }
    }

    async Task<Dictionary<string, object>> StatusAsync()
    {
        try {
            var s = await http.GetStringAsync(o.Origin + "/api/status");
            return json.Deserialize<Dictionary<string, object>>(s);
        } catch { return null; }
    }
    bool Matches(Dictionary<string, object> status)
    {
        return status != null && status.ContainsKey("schema") && status.ContainsKey("runtimeLabel") &&
            String.Equals(Convert.ToString(status["schema"]), o.Schema, StringComparison.Ordinal) &&
            String.Equals(Convert.ToString(status["runtimeLabel"]), Path.GetFileName(o.Runtime.TrimEnd('\\')), StringComparison.Ordinal);
    }
    async Task BootAsync()
    {
        Exception failure = null;
        try {
            // After a crash of this window its manager still saves the city before it closes. Wait for that.
            for (int i = 0; await StatusAsync() != null; i++) {
                if (i == 0) { Log("WAITING for the previous manager to close"); loading.Text = "Finishing your previous Genesis session…"; }
                if (i >= 120) throw new InvalidOperationException("Genesis is already open in another window or in your browser. Choose Quit Genesis there, then start Genesis again. Nothing was closed.");
                await Task.Delay(250);
            }
            loading.Text = "Starting Genesis…";
            var start = new ProcessStartInfo {
                FileName = "node.exe", Arguments = "\"" + Path.Combine(o.Root, "repo_scripts", "city-manager", "manager.js") + "\"",
                WorkingDirectory = o.Root, UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true,
                RedirectStandardOutput = true, RedirectStandardError = true
            };
            var env = start.EnvironmentVariables;
            env["GENESIS_OWNED_BY_WINDOW"] = "1"; // closing this pipe asks the manager to save and quit
            env["GENESIS_RUNTIME"] = o.Runtime; env["GENESIS_SAVE_SCHEMA"] = o.Schema;
            env["GENESIS_MANAGER_HOST"] = o.Host; env["GENESIS_MANAGER_PORT"] = o.Port.ToString();
            env["GENESIS_GAME_PORT"] = o.GamePort.ToString(); env["GENESIS_MANAGED_SAVES"] = o.Saves;
            env["PATH"] = Path.Combine(o.Root, ".rust-tools", "mingw", "mingw64", "bin") + ";" + env["PATH"];
            manager = new Process { StartInfo = start };
            manager.OutputDataReceived += delegate(object sender, DataReceivedEventArgs e) { if (e.Data != null) Log("manager: " + e.Data); };
            manager.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e) { if (e.Data != null) Log("manager stderr: " + e.Data); };
            if (!manager.Start()) throw new InvalidOperationException("Could not start Genesis manager.");
            manager.BeginOutputReadLine(); manager.BeginErrorReadLine();
            for (int i = 0; ; ++i)
            {
                if (manager.HasExited) throw new InvalidOperationException("Genesis manager stopped during startup (" + manager.ExitCode + ").");
                var status = await StatusAsync();
                if (status != null) {
                    if (!Matches(status)) throw new InvalidOperationException("The running manager is not the selected Genesis build.");
                    break;
                }
                if (i >= 80) throw new TimeoutException("Genesis manager did not become ready.");
                await Task.Delay(250);
            }
            Log("OWN MANAGER READY PID=" + manager.Id + " runtime=" + Path.GetFileName(o.Runtime));
            string version = CoreWebView2Environment.GetAvailableBrowserVersionString(null);
            Log("WEBVIEW2 RUNTIME " + version);
            var options = new CoreWebView2EnvironmentOptions();
            // Managed-save acknowledgments require the visible WebView renderer to stay responsive even while another window occludes it.
            options.AdditionalBrowserArguments = "--disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling";
            var browserEnvironment = await CoreWebView2Environment.CreateAsync(null, o.Profile, options);
            // The browser part of a crashed window can hold the settings profile for a few more seconds.
            for (int i = 0; ; i++) {
                try { await view.EnsureCoreWebView2Async(browserEnvironment); break; }
                catch (COMException ex) { if (ex.ErrorCode != unchecked((int)0x800700AA) || i >= 30) throw; if (i == 0) Log("WAITING for the previous window's browser"); }
                await Task.Delay(500);
            }
            var core = view.CoreWebView2;
            core.Settings.AreDefaultContextMenusEnabled = false;
            core.Settings.AreDevToolsEnabled = false;
            core.Settings.AreBrowserAcceleratorKeysEnabled = false;
            core.Settings.IsStatusBarEnabled = false;
            core.Settings.IsWebMessageEnabled = true;
            core.NavigationStarting += delegate(object s, CoreWebView2NavigationStartingEventArgs e) { if (!IsSameOrigin(e.Uri, o.Origin)) e.Cancel = true; };
            core.FrameNavigationStarting += delegate(object s, CoreWebView2NavigationStartingEventArgs e) { if (e.Uri != "about:blank" && !IsSameOrigin(e.Uri, o.GameOrigin) && !IsSameOrigin(e.Uri, o.Origin)) e.Cancel = true; };
            core.NewWindowRequested += delegate(object s, CoreWebView2NewWindowRequestedEventArgs e) { e.Handled = true; };
            core.PermissionRequested += delegate(object s, CoreWebView2PermissionRequestedEventArgs e) { e.State = CoreWebView2PermissionState.Deny; };
            core.FrameCreated += delegate(object sender, CoreWebView2FrameCreatedEventArgs e) {
                frame = e.Frame;
                frame.WebMessageReceived += delegate(object fs, CoreWebView2WebMessageReceivedEventArgs message) {
                    if (IsSameOrigin(message.Source,o.GameOrigin) && ReadWebMessage(message)=="genesis-host-toggle-fullscreen") ToggleFullscreen();
                };
            };
            core.WebMessageReceived += async delegate(object sender, CoreWebView2WebMessageReceivedEventArgs e) {
                if (!IsSameOrigin(e.Source, o.Origin)) return;
                string msg = ReadWebMessage(e);
                if (msg == null) { HandleManagerWindowRequest(e); return; }
                if (msg == "genesis-host-toggle-fullscreen") { ToggleFullscreen(); return; }
                if (msg != "genesis-manager-cleanly-closed") return;
                closedConfirmed = true;
                Log("MANAGED QUIT ACK");
                for (int i = 0; manager != null && !manager.HasExited && i < 200; i++) await Task.Delay(200);
                if (manager != null && !manager.HasExited) { closedConfirmed = false; closePending = false; Log("Manager did not terminate after acknowledged quit."); if (!o.Verify) MessageBox.Show("The save was acknowledged, but Genesis is still closing. Please wait and try again.", "Genesis"); return; }
                Log("MANAGER EXIT " + (manager == null ? "unknown" : manager.ExitCode.ToString()));
                if (manager != null && manager.ExitCode != 0) { ExitCode=1; closedConfirmed=false; closePending=false; return; }
                if (o.Verify && verifying) return;
                canClose = true; Close();
            };
            // Native fullscreen is not HTML fullscreen; Escape remains the game tool cancel key.
            // F11 is handled in both trusted local documents, even when focus is inside the game iframe.
            await core.AddScriptToExecuteOnDocumentCreatedAsync("(function(){if(location.origin!=="+json.Serialize(o.Origin)+"&&location.origin!=="+json.Serialize(o.GameOrigin)+")return;window.addEventListener('keydown',function(e){if(e.key!=='F11')return;e.preventDefault();e.stopImmediatePropagation();if(!e.repeat&&!e.altKey&&!e.ctrlKey&&!e.metaKey&&!e.shiftKey)chrome.webview.postMessage('genesis-host-toggle-fullscreen');},true);})();");
            // Only observe the trusted top-level manager. The Rust client remains unchanged.
            await core.AddScriptToExecuteOnDocumentCreatedAsync(
                "(function(){if(window!==window.top||location.origin!==" + json.Serialize(o.Origin) + ")return;let sent=false;function check(){if(!sent&&document.getElementById('status')?.textContent==='City saved and launcher closed. Use Genesis - Latest to restart.'){sent=true;chrome.webview.postMessage('genesis-manager-cleanly-closed');}}let start=()=>{new MutationObserver(check).observe(document.body,{subtree:true,childList:true,characterData:true});check();};if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',start,{once:true});else start();})();"
            );
            initialized = true;
            view.Visible = true; splash.Visible = false; view.BringToFront();
            core.Navigate(o.Origin + "/");
            if (o.Verify) { verifying = true; await VerifyAsync(); }
        } catch (Exception ex) { failure = ex; }
        if (failure != null) {
            var ex = failure;
            ExitCode = 1; Log("BOOT/TEST ERROR " + ex);
            if (o.Verify) {
                if (initialized && manager != null && !manager.HasExited) { try { Log("FAIL TOP "+await Script("(()=>({status:document.querySelector('#status')?.textContent,gameHidden:document.querySelector('#game')?.hidden}))()")); Log("FAIL FRAME "+await FrameScript("(()=>({time:window.cbReactApp?.state?.time?.time,project:window.cbReactApp?.state?.planning?.currentProject,status:document.querySelector('.cb-direct-status')?.textContent}))()")); await SaveCapture("genesis-desktop-failure"); } catch {} await RequestQuitAsync(); }
                else await QuitEmptyManagerAsync();
                if (closedConfirmed || manager == null || manager.HasExited) { canClose = true; Close(); }
            } else {
                loading.Text = ex.Message; splash.Visible = true; splash.BringToFront();
                if (!initialized) await QuitEmptyManagerAsync();
                canClose = manager == null || manager.HasExited;
                MessageBox.Show(ex.Message, "Genesis", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }
    }
    static bool IsSameOrigin(string candidate, string expected)
    {
        Uri u;
        return Uri.TryCreate(candidate, UriKind.Absolute, out u) && u.GetLeftPart(UriPartial.Authority) == expected && String.IsNullOrEmpty(u.UserInfo);
    }
    // Startup recovery only: if this app's manager has no city, authenticated
    // HTTP quit is safe. Never use this path for an active city or unknown manager.
    async Task QuitEmptyManagerAsync()
    {
        if (manager == null || manager.HasExited) return;
        try {
            var status = await StatusAsync();
            if (!Matches(status) || status["active"] != null || (bool)status["busy"]) return;
            string html = await http.GetStringAsync(o.Origin + "/");
            var token = System.Text.RegularExpressions.Regex.Match(html, "name=\"genesis-token\" content=\"([a-f0-9]{64})\"");
            if (!token.Success) return;
            using (var req = new HttpRequestMessage(HttpMethod.Post, o.Origin + "/api/quit")) {
                req.Headers.TryAddWithoutValidation("Origin", o.Origin);
                req.Headers.TryAddWithoutValidation("X-Genesis-Token", token.Groups[1].Value);
                req.Content = new StringContent("{}", System.Text.Encoding.UTF8, "application/json");
                var res = await http.SendAsync(req);
                if (res.IsSuccessStatusCode) {
                    for (int i = 0; i < 80 && !manager.HasExited; i++) await Task.Delay(200);
                    closedConfirmed = manager.HasExited && manager.ExitCode == 0;
                }
            }
        } catch (Exception ex) { Log("Empty manager cleanup: " + ex.Message); }
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool ShutdownBlockReasonCreate(IntPtr hwnd, string reason);
    [DllImport("user32.dll")] static extern bool ShutdownBlockReasonDestroy(IntPtr hwnd);
    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0x0016) { // WM_ENDSESSION
            if (m.WParam != IntPtr.Zero && manager != null && !manager.HasExited) {
                Log("WINDOWS SHUTDOWN: saving");
                try { manager.StandardInput.Close(); Log(manager.WaitForExit(30000) ? "WINDOWS SHUTDOWN: saved, exit " + manager.ExitCode : "WINDOWS SHUTDOWN: still saving"); }
                catch (Exception ex) { Log("WINDOWS SHUTDOWN: " + ex.Message); }
                canClose = true;
            }
            ShutdownBlockReasonDestroy(Handle);
        }
        base.WndProc(ref m);
    }
    async void OnClosing(object sender, FormClosingEventArgs e)
    {
        if (canClose || (manager != null && manager.HasExited && closedConfirmed)) return;
        // Windows is shutting down: allow it, and save in WM_ENDSESSION below while Windows waits for us.
        if (e.CloseReason == CloseReason.WindowsShutDown) { ShutdownBlockReasonCreate(Handle, "Genesis is saving your city."); return; }
        e.Cancel = true;
        if (closePending) return;
        if (!initialized) {
            if (manager == null || manager.HasExited) { canClose = true; BeginInvoke((Action)Close); }
            else { await QuitEmptyManagerAsync(); if (closedConfirmed) { canClose = true; BeginInvoke((Action)Close); } }
            return;
        }
        await RequestQuitAsync();
    }
    async Task RequestQuitAsync()
    {
        if (closePending) return;
        closePending = true;
        try {
            bool clicked = false;
            for (int i = 0; i < 240 && !closedConfirmed; i++) {
                if (!clicked) {
                    string result = await view.CoreWebView2.ExecuteScriptAsync("(()=>{const q=document.getElementById('quit-launcher');if(!q||q.disabled)return false;q.click();return true;})()");
                    clicked = result == "true";
                    if (clicked) Log("QUIT CLICK accepted");
                }
                if (manager != null && manager.HasExited && closedConfirmed) break;
                await Task.Delay(250);
            }
            if (!closedConfirmed) {
                Log("QUIT NOT ACKNOWLEDGED; NO FORCE CLOSE");
                try { Log("QUIT DIAGNOSTIC "+await Script("(()=>({status:document.querySelector('#status')?.textContent,gameHidden:document.querySelector('#game')?.hidden,quitDisabled:document.querySelector('#quit-launcher')?.disabled,button:document.querySelector('#show-menu')?.textContent}))()")); } catch {}
                if (!o.Verify) MessageBox.Show("Genesis could not confirm a clean save. The game has not been forcibly closed. Try Save & return to main menu, then close again.", "Genesis", MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
        } catch (Exception ex) { Log("QUIT ERROR " + ex.Message); }
        finally { closePending = false; }
    }
    async Task<bool> WaitAsync(Func<Task<bool>> predicate, int seconds, string label)
    {
        var limit = Stopwatch.StartNew();
        while (limit.Elapsed.TotalSeconds < seconds) {
            try { if (await predicate()) { Log("PASS " + label); return true; } } catch {}
            await Task.Delay(250);
        }
        throw new TimeoutException(label);
    }
    Task<string> Script(string js) { return view.CoreWebView2.ExecuteScriptAsync(js); }
    async Task<string> FrameScript(string js)
    {
        var f = frame; if (f == null || f.IsDestroyed() != 0) return "null";
        return await f.ExecuteScriptAsync(js);
    }
    async Task WaitTop(string js, int seconds, string label) { await WaitAsync(async () => await Script(js) == "true", seconds, label); }
    async Task WaitFrame(string js, int seconds, string label) { await WaitAsync(async () => await FrameScript(js) == "true", seconds, label); }
    async Task SaveCapture(string name)
    {
        using (var stream = File.Create(Path.Combine(o.Fixture, name + "-content.png")))
            await view.CoreWebView2.CapturePreviewAsync(CoreWebView2CapturePreviewImageFormat.Png, stream);
        // PrintWindow captures this app's own native HWND, not the user's desktop.
        using (var bitmap = new Bitmap(Width, Height))
        using (var graphics = Graphics.FromImage(bitmap)) {
            var hdc = graphics.GetHdc(); bool ok = false;
            try { ok = PrintWindow(Handle, hdc, 2); } finally { graphics.ReleaseHdc(hdc); }
            if (ok) bitmap.Save(Path.Combine(o.Fixture, name + "-window.png"), ImageFormat.Png);
        }
        Log("CAPTURE " + name + " HWND=" + Handle + " native title=" + Text + " client=" + ClientSize);
    }
    async Task SendMouseClick(int x, int y)
    {
        var core = view.CoreWebView2;
        var args = new Dictionary<string,object>{{"type","mousePressed"},{"x",x},{"y",y},{"button","left"},{"clickCount",1}};
        await core.CallDevToolsProtocolMethodAsync("Input.dispatchMouseEvent",json.Serialize(args));
        args["type"]="mouseReleased";
        await core.CallDevToolsProtocolMethodAsync("Input.dispatchMouseEvent",json.Serialize(args));
        await Task.Delay(350);
    }

    async Task SendF11()
    {
        var core=view.CoreWebView2;
        var args=new Dictionary<string,object>{{"type","keyDown"},{"key","F11"},{"code","F11"},{"windowsVirtualKeyCode",122},{"nativeVirtualKeyCode",122}};
        await core.CallDevToolsProtocolMethodAsync("Input.dispatchKeyEvent",json.Serialize(args));
        args["type"]="keyUp";
        await core.CallDevToolsProtocolMethodAsync("Input.dispatchKeyEvent",json.Serialize(args));
        await Task.Delay(350);
    }
    bool FullscreenBoundsCorrect()
    {
        return fullscreen && FormBorderStyle==FormBorderStyle.None && WindowState==FormWindowState.Normal && Bounds==Screen.FromControl(this).Bounds;
    }
    async Task VerifyModeAndFocusAsync()
    {
        if(!FullscreenBoundsCorrect() || !ReadFullscreenPreference()) throw new InvalidOperationException("Fresh profile did not start native fullscreen on its own screen.");
        Log("PASS default native fullscreen on monitor "+Screen.FromControl(this).DeviceName+" "+Bounds);
        await SaveCapture("genesis-desktop-fullscreen");
        await Script("window.__hostWindowState=null;chrome.webview.addEventListener('message',e=>{if(e.data?.channel==='genesis-window-v1'&&e.data?.type==='state')window.__hostWindowState=e.data.fullscreen;});chrome.webview.postMessage({channel:'genesis-window-v1',type:'get'});true");
        await WaitTop("window.__hostWindowState===true",10,"trusted manager queried true fullscreen state");

        view.Focus();
        await SendF11();
        await WaitAsync(()=>Task.FromResult(!fullscreen && FormBorderStyle==FormBorderStyle.Sizable && !ReadFullscreenPreference()),10,"F11 entered windowed mode and saved false preference");
        var normal=Bounds;
        await SendF11();
        await WaitAsync(()=>Task.FromResult(FullscreenBoundsCorrect() && ReadFullscreenPreference()),10,"F11 entered fullscreen and saved true preference");
        await SendF11();
        await WaitAsync(()=>Task.FromResult(!fullscreen && Bounds==normal && !ReadFullscreenPreference()),10,"F11 restored exact windowed geometry and persisted preference");
                await WaitTop("window.__hostWindowState===false",10,"manager received F11 windowed state");
        await Script("chrome.webview.postMessage({channel:'genesis-window-v1',type:'set',fullscreen:true});true");
        await WaitAsync(()=>Task.FromResult(FullscreenBoundsCorrect()&&ReadFullscreenPreference()),10,"trusted manager Graphics request enabled and persisted fullscreen");
        await WaitTop("window.__hostWindowState===true",10,"manager received explicit fullscreen state");
        await Script("chrome.webview.postMessage({channel:'genesis-window-v1',type:'set',fullscreen:false});true");
        await WaitAsync(()=>Task.FromResult(!fullscreen&&Bounds==normal&&!ReadFullscreenPreference()),10,"trusted manager Graphics request restored and persisted windowed mode");
        await WaitTop("window.__hostWindowState===false",10,"manager received explicit windowed state");

        // Exercise the return from a maximized window as well as a normal one.
        WindowState=FormWindowState.Maximized;
        await Task.Delay(350);
        await SendF11();
        await WaitAsync(()=>Task.FromResult(FullscreenBoundsCorrect()),10,"F11 from maximized window enters monitor fullscreen");
        await SendF11();
        await WaitAsync(()=>Task.FromResult(!fullscreen && WindowState==FormWindowState.Maximized),10,"F11 restores maximized windowed state");
        WindowState=FormWindowState.Normal;
        Bounds=normal;
        await WaitTop("innerWidth>=1400&&innerHeight>=850",10,"normal window returned");
        await Script("window.__nativeFocusLossCount=0;window.addEventListener('genesis-host-deactivated',()=>window.__nativeFocusLossCount++)");
        Activate(); view.Focus(); await Task.Delay(350);
        string before=await Script("window.__nativeFocusLossCount||0");
        using(var focusTest=new Form { Text="Genesis focus test (temporary)", StartPosition=FormStartPosition.CenterParent, Size=new Size(280,130), ShowInTaskbar=false }) {
            focusTest.Show(this);focusTest.Activate();
            await WaitTop("(window.__nativeFocusLossCount||0)>"+before,10,"actual native window deactivation reached trusted manager");
            focusTest.Close();
        }
        Activate();view.Focus();
        Log("ACTUAL HOST DEACTIVATION COUNT "+await Script("window.__nativeFocusLossCount||0"));
    }


    async Task VerifyActiveFocusResetAsync()
    {
        await Script("document.getElementById('game-frame').focus();true");
        var keyArgs=new Dictionary<string,object>{{"type","rawKeyDown"},{"key","Alt"},{"code","AltLeft"},{"windowsVirtualKeyCode",18},{"nativeVirtualKeyCode",18},{"modifiers",1}};
        await view.CoreWebView2.CallDevToolsProtocolMethodAsync("Input.dispatchKeyEvent",json.Serialize(keyArgs));
        await WaitFrame("window.cbReactApp.state.camera.rotating===true",10,"Alt-down activated camera rotation before actual deactivation");
        string before=await Script("window.__nativeFocusLossCount||0");
        using(var focusTest=new Form { Text="Genesis focus test (temporary)", StartPosition=FormStartPosition.CenterParent, Size=new Size(280,130), ShowInTaskbar=false }) {
            focusTest.Show(this);focusTest.Activate();
            await WaitTop("(window.__nativeFocusLossCount||0)>"+before,10,"actual native deactivation reached manager during active game");
            // Intentionally do not send Alt key-up. The native host and exact
            // parent-to-game relay must reset the real camera state themselves.
            await WaitFrame("(()=>{let c=window.cbReactApp.state.camera;return !c.rotating&&!c.panning&&!c.zooming&&c.keyboardPanning.x===0&&c.keyboardPanning.y===0;})()",10,"active game camera reset on native deactivation with missing Alt-up");
            focusTest.Close();
        }
        Activate();view.Focus();await Script("document.getElementById('game-frame').focus();true");
        keyArgs["type"]="keyUp";keyArgs["modifiers"]=0;
        await view.CoreWebView2.CallDevToolsProtocolMethodAsync("Input.dispatchKeyEvent",json.Serialize(keyArgs));
    }


    async Task VerifyGraphicsDisplayRowAsync()
    {
        await Script("document.querySelector('[data-section=settings]').click();document.querySelector('[data-settings-category=graphics]').click();true");
        await WaitTop("(()=>{let e=document.querySelector('#window-mode');return !!e&&e.value==='windowed'&&e.getClientRects().length>0;})()",10,"actual Graphics window mode displays native confirmed windowed state");
        await Script("(()=>{let e=document.querySelector('#window-mode');e.value='fullscreen';e.dispatchEvent(new Event('change',{bubbles:true}));return true;})()");
        await WaitAsync(()=>Task.FromResult(FullscreenBoundsCorrect()&&ReadFullscreenPreference()),10,"actual Graphics select applied native fullscreen and saved preference");
        await WaitTop("document.querySelector('#window-mode')?.value==='fullscreen'",10,"Graphics row confirmed fullscreen state");
        await SaveCapture("genesis-desktop-fullscreen-graphics");
        await SendF11();
        await WaitAsync(()=>Task.FromResult(!fullscreen&&!ReadFullscreenPreference()),10,"F11 persisted windowed while Graphics row visible");
        await WaitTop("document.querySelector('#window-mode')?.value==='windowed'",10,"actual Graphics select reflected F11 windowed state");
        await Script("document.querySelector('#reset-settings').click();true");
        await WaitAsync(()=>Task.FromResult(FullscreenBoundsCorrect()&&ReadFullscreenPreference()),10,"actual Reset all restored fullscreen default");
        await WaitTop("document.querySelector('#window-mode')?.value==='fullscreen'",10,"Graphics confirmed reset fullscreen default");
        await Script("(()=>{let e=document.querySelector('#window-mode');e.value='windowed';e.dispatchEvent(new Event('change',{bubbles:true}));return true;})()");
        await WaitAsync(()=>Task.FromResult(!fullscreen&&!ReadFullscreenPreference()),10,"actual Graphics select restored native windowed state and saved preference");
        await WaitTop("document.querySelector('#window-mode')?.value==='windowed'",10,"Graphics confirmed restored windowed mode");
        await SaveCapture("genesis-desktop-windowed-graphics");
        await Script("document.querySelector('[data-section=credits]').click();true");
    }

    async Task VerifyAsync()
    {
        await WaitTop("!!document.querySelector('#page-credits:not([hidden])')&&document.querySelector('header .brand-wordmark')?.textContent==='GENESIS'", 25, "native WebView2 credits loaded");
        await VerifyModeAndFocusAsync();
        await VerifyGraphicsDisplayRowAsync();
        await SaveCapture("genesis-desktop-menu");
        // Test actual native host resize, not just a browser-emulated viewport.
        Size normal = ClientSize;
        ClientSize = new Size(500,650);
        await WaitTop("innerWidth<=505&&innerWidth>=495&&innerHeight<=655&&innerHeight>=645", 10, "native WebView2 resized to 500x650");
        const string noScroll = "(()=>{let d=document.documentElement;let all=[...document.querySelectorAll('[data-section]')];return d.scrollWidth<=d.clientWidth+1&&d.scrollHeight<=d.clientHeight+1&&all.length===5&&all.every(t=>{let r=t.getBoundingClientRect();return r.width>0&&r.height>0&&r.x>=-1&&r.y>=-1&&r.right<=innerWidth+1&&r.bottom<=innerHeight+1;});})()";
        await WaitTop(noScroll, 10, "all five menu tabs visible without document scrolling at native 500x650");
        Log("NARROW MENU DIMENSIONS "+await Script("(()=>({width:innerWidth,height:innerHeight,documentWidth:document.documentElement.scrollWidth,documentHeight:document.documentElement.scrollHeight,tabs:[...document.querySelectorAll('[data-section]')].map(e=>e.dataset.section)}))()"));
        await SaveCapture("genesis-desktop-narrow-credits");
        await Script("document.querySelector('[data-section=settings]').click()");
        await WaitTop(noScroll,10,"settings menu fits native narrow viewport with all tabs visible");
        await SaveCapture("genesis-desktop-narrow-settings");
        await Script("document.querySelector('[data-section=credits]').click()");
        ClientSize = new Size(360,440);
        await WaitTop("innerWidth<=365&&innerWidth>=355&&innerHeight<=445&&innerHeight>=435", 10, "native WebView2 resized to minimum client 360x440");
        await WaitTop(noScroll, 10, "all five menu tabs visible without document scrolling at native 360x440");
        Log("MINIMUM MENU DIMENSIONS "+await Script("(()=>({width:innerWidth,height:innerHeight,documentWidth:document.documentElement.scrollWidth,documentHeight:document.documentElement.scrollHeight,tabs:[...document.querySelectorAll('[data-section]')].map(e=>e.dataset.section)}))()"));
        await SaveCapture("genesis-desktop-minimum-credits");
        await Script("document.querySelector('[data-section=settings]').click()");
        await WaitTop(noScroll,10,"settings menu fits native minimum viewport with all tabs visible");
        await SaveCapture("genesis-desktop-minimum-settings");
        await Script("document.querySelector('[data-section=credits]').click()");
        ClientSize = normal;
        await WaitTop("innerWidth>=1400&&innerHeight>=850", 10, "native normal window size restored");
        await Script("document.querySelector('#new-world').click();document.querySelector('#city-name').value='Desktop shell verification';document.querySelector('#new-form').requestSubmit()");
        await WaitFrame("!!(window.cbReactApp&&window.cbReactApp.state.time.time[0]>0&&document.querySelector('#roads')&&document.querySelector('#logo')?.textContent==='GENESIS')", 50, "real native Rust/wasm simulation");
        Log("CLOSE IN-GAME MENU "+await FrameScript("(()=>{let b=document.querySelector('.window.menu .close-window');if(b)b.click();return !!b;})()"));
        await Task.Delay(750);
        Log("ROAD TOOL CLICK "+await FrameScript("(()=>{let b=document.querySelector('#roads');if(!b)return {missing:true};let r={disabled:b.disabled,html:b.outerHTML.slice(0,200)};b.click();return r;})()"));
        await Task.Delay(750);
        Log("AFTER TOOL CLICK "+await FrameScript("(()=>{let p=window.cbReactApp?.state?.planning;return {mode:p?.planningMode,project:p?.currentProject,keys:Object.keys(p?.projects||{}),status:document.querySelector('.cb-direct-status')?.textContent,t:window.cbReactApp?.state?.time?.time};})()"));
        await WaitFrame("(()=>{let p=window.cbReactApp.state.planning;return !!(p.currentProject&&p.projects[p.currentProject]);})()", 25, "real construction tool");
        int w = ClientSize.Width, h = ClientSize.Height;
        await SendMouseClick((int)(w*.28),(int)(h*.40));
        await WaitFrame("(()=>{let p=window.cbReactApp.state.planning;return !!(p.projects[p.currentProject]?.undoable_history.length>=1);})()",15,"first road point acknowledged");
        await SendMouseClick((int)(w*.46),(int)(h*.40));
        await WaitFrame("(()=>{let p=window.cbReactApp.state.planning;return !!(p.projects[p.currentProject]?.undoable_history.length>=2);})()",15,"second road point acknowledged");
        await SendMouseClick((int)(w*.66),(int)(h*.50));
        await WaitFrame("(()=>{let p=window.cbReactApp.state.planning;return !!(p.projects[p.currentProject]?.undoable_history.length>=3);})()",15,"third road point acknowledged");
        // Finish only after the actual native acknowledgement of the endpoint.
        await SendMouseClick((int)(w*.66),(int)(h*.50));
        await WaitFrame("Object.values(window.cbReactApp.state.planning.master.gestures||{}).some(g=>g[0].intent.Road)", 35, "real road built via native pointer events");
        string roadIds = await FrameScript("Object.entries(window.cbReactApp.state.planning.master.gestures).filter(([id,g])=>g[0].intent.Road).map(([id])=>id)");
        Log("ROAD IDS " + roadIds);
                await FrameScript("chrome.webview.postMessage({channel:'genesis-window-v1',type:'set',fullscreen:true});true");
        await Task.Delay(350);
        if(fullscreen) throw new InvalidOperationException("Game frame was allowed to set manager display preference.");
        Log("PASS game frame cannot directly set display preference");

        await VerifyActiveFocusResetAsync();
        // F11 should work while focus is in the actual game frame, not just its menu.
        await SendF11();
        await WaitAsync(()=>Task.FromResult(FullscreenBoundsCorrect()),10,"F11 from actual game toggled fullscreen");
        await WaitFrame("window.cbReactApp&&window.cbReactApp.state.time.time[0]>0",10,"actual game still running fullscreen");
        await SendF11();
        await WaitAsync(()=>Task.FromResult(!fullscreen && FormBorderStyle==FormBorderStyle.Sizable),10,"F11 returned from actual game to windowed");
        await SaveCapture("genesis-desktop-game");
        await Script("document.querySelector('#show-menu').click();document.querySelector('#save-exit').click()");
        await WaitTop("document.querySelector('.save-row small')?.textContent?.startsWith('Saved')===true", 50, "safe save and return menu");
        var saved = Directory.GetDirectories(o.Saves).Where(p=>Path.GetFileName(p).StartsWith("city-")).Single();
        if (File.Exists(Path.Combine(saved,"__cb_unclean")) || File.ReadAllText(Path.Combine(saved,"__cb_version.txt")).Trim()!=o.Schema) throw new InvalidOperationException("Save marker mismatch.");
        Log("CLEAN SAVED CITY " + Path.GetFileName(saved));
        await Script("document.querySelector('#continue-world').click()");
        await WaitFrame("(()=>{let a=window.cbReactApp?.state?.planning?.master?.gestures;return !!a&&" + roadIds + ".every(id=>a[id]?.[0]?.intent.Road);})()", 50, "exact road recovered after reload");
        await SaveCapture("genesis-desktop-reopened");
        // Exercise the real native close handler while a city is active, which
        // must use the existing managed safe-quit transaction and ACK.
        Close();
        await WaitAsync(async ()=>{await Task.Delay(10);return closedConfirmed&&manager.HasExited&&manager.ExitCode==0;}, 60, "native close cleaned manager and simulation");
        if (File.Exists(Path.Combine(saved,"__cb_unclean"))) throw new InvalidOperationException("Dirty city after native close.");
        Log("PASS ALL NATIVE DESKTOP TESTS"); verifying = false; canClose = true; Close();
    }
}


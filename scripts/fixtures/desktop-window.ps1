param([Parameter(Mandatory = $true)][string]$Directory)

$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies 'System.Windows.Forms', 'System.Drawing' -TypeDefinition @"
using System;
using System.IO;
using System.Drawing;
using System.Windows.Forms;

public sealed class WindowFixture : Form {
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams {
        get { var cp = base.CreateParams; cp.ExStyle |= 0x08000000; return cp; }
    }
    public WindowFixture(string directory) {
        Text = "agent-mcp-" + System.Diagnostics.Process.GetCurrentProcess().Id;
        ShowInTaskbar = false;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = new Rectangle(SystemInformation.VirtualScreen.Left - 1200, -800, 600, 300);
        var field = new TextBox { AccessibleName = "Draft", Left = 24, Top = 36, Width = 400 };
        var button = new Button { Text = "Save", Left = 24, Top = 110, Width = 160 };
        var receipt = new Label { Text = "Pending", Left = 24, Top = 180, Width = 300 };
        Controls.AddRange(new Control[] { field, button, receipt });
        int saves = 0;
        button.Click += (s, e) => {
            File.WriteAllText(Path.Combine(directory, "saved"), field.Text);
            File.WriteAllText(Path.Combine(directory, "count"), (++saves).ToString());
            receipt.Text = "Saved locally";
        };
        var end = DateTime.UtcNow.AddSeconds(120);
        bool minimized = false;
        var timer = new Timer { Interval = 50 };
        timer.Tick += (s, e) => {
            if (IsDisposed || File.Exists(Path.Combine(directory, "stop")) || DateTime.UtcNow >= end) {
                timer.Stop();
                Close();
                return;
            }
            if (!minimized && File.Exists(Path.Combine(directory, "minimize"))) {
                minimized = true;
                WindowState = FormWindowState.Minimized;
                File.WriteAllText(Path.Combine(directory, "minimized"), Text);
            }
        };
        Activated += (s, e) => File.WriteAllText(Path.Combine(directory, "activated"), "yes");
        Shown += (s, e) => {
            timer.Start();
            File.WriteAllText(Path.Combine(directory, "ready"), Text);
        };
    }
    public static void Run(string directory) {
        Application.EnableVisualStyles();
        Application.Run(new WindowFixture(directory));
    }
}
"@
[WindowFixture]::Run($Directory)

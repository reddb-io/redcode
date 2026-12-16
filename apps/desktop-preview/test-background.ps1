# Windows PowerShell 5.1. Only the two controls created inside this process are addressable.
# WinForms UI Automation writes and button invocations activated this fixture.
# Use its cooperative API for both actions and UI Automation only for readback.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes, WindowsBase
$refs = @(
    [System.Windows.Forms.Form].Assembly.Location
    [System.Drawing.Point].Assembly.Location
    [System.Windows.Automation.AutomationElement].Assembly.Location
    [System.Windows.Automation.AutomationProperty].Assembly.Location
    [System.Windows.Rect].Assembly.Location
    [System.Linq.Enumerable].Assembly.Location
)
Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Drawing;
using System.Windows.Automation;
using System.Windows.Forms;
using System.Threading;
using System.Runtime.InteropServices;

public sealed class RedcodeBackgroundFixture : Form {
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr window, int mode);
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams {
        get { var p = base.CreateParams; p.ExStyle |= 0x08000000; return p; }
    }
    readonly Button[] buttons = new Button[2];
    readonly TextBox[] fields = new TextBox[2];
    readonly int[] hits = new int[2];
    readonly Point[] pointers = new Point[2];
    readonly IntPtr[] targets = new IntPtr[4];
    string error = "No response";
    bool activated;
    IntPtr ownedWindow;
    volatile string step="initialization";
    string activation;
    RedcodeBackgroundFixture() {
        Text = "Redcode background interaction test";
        StartPosition = FormStartPosition.Manual;
        Location = new Point(-24000,-24000);
        Size = new Size(560,260);
        ShowInTaskbar = false;
        for (int i=0; i<2; i++) {
            int slot=i;
            fields[i]=new TextBox { Left=20, Top=30+i*75, Width=190, AccessibleName="Field "+i };
            buttons[i]=new Button { Left=230, Top=30+i*75, Width=130, Text="Apply "+i };
            buttons[i].Click += delegate {
                hits[slot]++;
                pointers[slot] = new Point(buttons[slot].Right+5,buttons[slot].Top);
                Invalidate();
            };
            Controls.Add(fields[i]); Controls.Add(buttons[i]);
        }
        Activated += delegate {if (GetForegroundWindow()==Handle){activated=true;activation=step;}};
    }
    void StartWork(){
            ownedWindow=Handle;
            ShowWindow(Handle,4);
            for(int i=0;i<2;i++) {
                targets[2*i]=fields[i].Handle;
                targets[2*i+1]=buttons[i].Handle;
            }
            var worker = new Thread(Exercise) { IsBackground=true };
            worker.SetApartmentState(ApartmentState.MTA);
            worker.Start();
    }
    protected override void OnPaint(PaintEventArgs e) {
        base.OnPaint(e);
        for(int i=0;i<2;i++) if(hits[i]>0) {
            e.Graphics.DrawString("▶ Agent "+(i+1), Font, i==0?Brushes.Crimson:Brushes.Blue, pointers[i]);
        }
    }
    void Exercise() {
        try {
            for(int i=0;i<2;i++) {
                var field = AutomationElement.FromHandle(targets[i*2]);
                var button = AutomationElement.FromHandle(targets[i*2+1]);
                if(field.Current.ProcessId!=System.Diagnostics.Process.GetCurrentProcess().Id ||
                   button.Current.ProcessId!=field.Current.ProcessId) throw new Exception("Target mismatch");
                if(GetForegroundWindow()==ownedWindow) throw new Exception("Application is foreground before the action");
                step="Cooperative edit";
                int slot=i;
                Invoke(new Action(delegate { fields[slot].Text="agent-"+slot; }));
                if(((ValuePattern)field.GetCurrentPattern(ValuePattern.Pattern)).Current.Value!="agent-"+i)
                    throw new Exception("Text readback failed");
                if(GetForegroundWindow()==ownedWindow) throw new Exception("Cooperative edit activated target");
                step="Cooperative button";
                Invoke(new Action(delegate { buttons[slot].PerformClick(); }));
                if(GetForegroundWindow()==ownedWindow) throw new Exception("Cooperative button activated target");
            }
            Invoke(new Action(delegate {
                if(fields[0].Text!="agent-0" || fields[1].Text!="agent-1") throw new Exception("Field isolation failed");
            }));
            error=null;
        } catch(Exception ex) { error=ex.Message; }
        finally { if(!IsDisposed) BeginInvoke(new Action(Close)); }
    }
    public static void Verify() {
        using(var fixture=new RedcodeBackgroundFixture()) {
            using(var clock=new System.Windows.Forms.Timer { Interval=18000 }){
                clock.Tick += delegate {fixture.Close();};
                clock.Start();
                fixture.FormClosed += delegate {Application.ExitThread();};
                fixture.StartWork();
                Application.Run();
            }
            if(fixture.error!=null) throw new Exception(fixture.error);
            if(fixture.activated || GetForegroundWindow()==fixture.ownedWindow) throw new Exception("Fixture was activated at "+fixture.activation);
            if(fixture.hits[0]!=1 || fixture.hits[1]!=1 || fixture.pointers[0]==fixture.pointers[1])
                throw new Exception("Unexpected target state");
        }
    }
}
'@
[RedcodeBackgroundFixture]::Verify()
Write-Output 'Passed. Two logical indicators, two cooperative edits and button actions, two UIA readbacks. The fixture remained inactive.'

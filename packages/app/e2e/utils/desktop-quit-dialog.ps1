param([int]$Owner, [string]$Button)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

$process = [System.Windows.Automation.PropertyCondition]::new(
  [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $Owner)
$title = [System.Windows.Automation.PropertyCondition]::new(
  [System.Windows.Automation.AutomationElement]::NameProperty, 'Quit Redcode')
$window = [System.Windows.Automation.AutomationElement]::RootElement.FindFirst(
  [System.Windows.Automation.TreeScope]::Children,
  [System.Windows.Automation.AndCondition]::new($process, $title))
$buttons = @()
if ($null -ne $window) {
  $type = [System.Windows.Automation.PropertyCondition]::new(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::Button)
  $buttons = @($window.FindAll([System.Windows.Automation.TreeScope]::Descendants, $type) |
    Where-Object {
      $parent = [System.Windows.Automation.TreeWalker]::ControlViewWalker.GetParent($_)
      $_.Current.IsEnabled -and -not $_.Current.IsOffscreen -and
        $parent.Current.ControlType -ne [System.Windows.Automation.ControlType]::TitleBar
    })
}

if ($Button) {
  $matches = @($buttons | Where-Object { $_.Current.Name -ceq $Button })
  if ($matches.Count -ne 1) { throw "Expected one native dialog button named '$Button'" }
  $pattern = $matches[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
  $pattern.Invoke()
} else {
  ConvertTo-Json -Compress -InputObject @($buttons | ForEach-Object { $_.Current.Name })
}

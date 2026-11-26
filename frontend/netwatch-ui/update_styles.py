import os
import re

def update_file(path):
    with open(path, 'r') as f:
        content = f.read()

    # Dark mode to Light Mode Glassmorphism replacements
    # Backgrounds
    content = content.replace('bg-[#020617]', 'bg-transparent')
    content = content.replace('bg-[#0D0D12]', 'bg-white/40')
    content = content.replace('bg-black/80', 'bg-slate-900/40 backdrop-blur-md')
    content = content.replace('bg-black/40', 'bg-white/50')
    content = content.replace('bg-white/[0.03]', 'bg-white/40')
    content = content.replace('bg-white/[0.02]', 'bg-white/40')
    content = content.replace('bg-white/[0.01]', 'bg-white/30')
    content = content.replace('bg-white/5', 'bg-white/60')
    
    # Borders
    content = content.replace('border-white/5', 'border-white/60')
    content = content.replace('border-white/10', 'border-white/60')
    content = content.replace('border-white/20', 'border-white/80')
    content = content.replace('border-white/30', 'border-white')
    
    # Text
    content = content.replace('text-white', 'text-slate-900')
    content = content.replace('text-slate-300', 'text-slate-600')
    content = content.replace('text-slate-400', 'text-slate-500')
    content = content.replace('text-slate-500', 'text-slate-600')
    
    # In specific, some hovers
    content = content.replace('hover:text-white', 'hover:text-slate-900')
    content = content.replace('hover:border-white/10', 'hover:border-white')
    content = content.replace('hover:border-white/20', 'hover:border-white')
    content = content.replace('hover:bg-white/[0.05]', 'hover:bg-white/70')
    content = content.replace('hover:bg-white/5', 'hover:bg-white/70')

    # Accent colors
    # Switch some generic blues to indigo for elegance
    content = content.replace('text-blue-500', 'text-indigo-600')
    content = content.replace('text-blue-400', 'text-indigo-600')
    content = content.replace('bg-blue-600', 'bg-indigo-600')
    content = content.replace('bg-blue-500', 'bg-indigo-500')
    content = content.replace('border-blue-500', 'border-indigo-400')
    content = content.replace('border-blue-400', 'border-indigo-400')
    content = content.replace('shadow-blue-500', 'shadow-indigo-500')
    content = content.replace('shadow-blue-600', 'shadow-indigo-600')

    with open(path, 'w') as f:
        f.write(content)

for root, dirs, files in os.walk('/Users/yodhi/Project Odin/NetWatch/frontend/netwatch-ui/src'):
    for file in files:
        if file.endswith('.jsx'):
            update_file(os.path.join(root, file))

print("Style migration complete.")

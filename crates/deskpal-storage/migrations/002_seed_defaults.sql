-- 002: built-in personas, roles, wellbeing rules and default settings.

INSERT INTO personas (id, name, description, dialogue_templates) VALUES
('persona_cheerful', 'Cheerful', 'Upbeat and encouraging.', json('{
  "en": {"task_start": ["Time to start {task}! You got this!"], "task_due_soon": ["{task} is due in {minutes_left} min - almost there!"], "task_overdue": ["{task} is overdue. Let''s finish it together!"], "drink": ["Sip some water!"], "eat": ["Snack time!"], "rest": ["Rest your eyes for a bit."], "move": ["Stretch break!"], "daily_planning_prompt": ["Good morning! What are we doing today?"]},
  "id": {"task_start": ["Waktunya mulai {task}! Semangat!"], "task_due_soon": ["{task} tinggal {minutes_left} menit lagi!"], "task_overdue": ["{task} sudah lewat tenggat. Yuk selesaikan!"], "drink": ["Minum air dulu yuk!"], "eat": ["Jangan lupa makan!"], "rest": ["Istirahatkan matamu sebentar."], "move": ["Ayo peregangan!"], "daily_planning_prompt": ["Pagi! Hari ini mau mengerjakan apa?"]}
}')),
('persona_calm', 'Calm', 'Gentle and quiet reminders.', json('{
  "en": {"task_start": ["{task} can begin now."], "task_due_soon": ["{task} is due in {minutes_left} minutes."], "task_overdue": ["{task} has passed its deadline."], "drink": ["A glass of water might help."], "eat": ["Consider a meal."], "rest": ["A short rest is good."], "move": ["Maybe walk around a little."], "daily_planning_prompt": ["Shall we plan the day?"]},
  "id": {"task_start": ["{task} bisa dimulai sekarang."], "task_due_soon": ["{task} berakhir dalam {minutes_left} menit."], "task_overdue": ["{task} sudah melewati tenggat."], "drink": ["Segelas air mungkin membantu."], "eat": ["Mungkin saatnya makan."], "rest": ["Istirahat sejenak itu baik."], "move": ["Coba jalan-jalan sebentar."], "daily_planning_prompt": ["Mau rencanakan hari ini?"]}
}')),
('persona_professional', 'Professional', 'Concise and direct.', json('{
  "en": {"task_start": ["Start: {task}."], "task_due_soon": ["{task}: {minutes_left} min left."], "task_overdue": ["Overdue: {task}."], "drink": ["Hydrate."], "eat": ["Meal break."], "rest": ["Screen break."], "move": ["Movement break."], "daily_planning_prompt": ["Daily planning: list today''s tasks."]},
  "id": {"task_start": ["Mulai: {task}."], "task_due_soon": ["{task}: sisa {minutes_left} menit."], "task_overdue": ["Lewat tenggat: {task}."], "drink": ["Minum."], "eat": ["Waktu makan."], "rest": ["Istirahat layar."], "move": ["Waktu bergerak."], "daily_planning_prompt": ["Perencanaan harian: catat tugas hari ini."]}
}'));

INSERT INTO roles (id, name, description, rules) VALUES
('role_admin', 'Admin', 'Daily planning prompt.', json('[
  {"trigger": {"type": "daily_at", "time": "09:00"}, "condition": {"type": "always"}, "action": {"type": "speak", "line": "daily_planning_prompt", "priority": 1}}
]')),
('role_deadline', 'Deadline Keeper', 'Task start, due-soon and overdue alerts.', json('[
  {"trigger": {"type": "task_start"}, "condition": {"type": "task_open"}, "action": {"type": "speak", "line": "task_start", "priority": 3}},
  {"trigger": {"type": "task_due_soon", "minutes_before": 15}, "condition": {"type": "task_open"}, "action": {"type": "speak", "line": "task_due_soon", "priority": 4}},
  {"trigger": {"type": "task_overdue"}, "condition": {"type": "task_open"}, "action": {"type": "speak", "line": "task_overdue", "priority": 5}}
]')),
('role_wellness', 'Wellness Buddy', 'Drink, eat, rest and move reminders.', json('[
  {"trigger": {"type": "wellbeing_due"}, "condition": {"type": "not_idle"}, "action": {"type": "speak", "line": "{kind}", "priority": 2}}
]'));

INSERT INTO wellbeing_rules (id, kind, interval_minutes, active_from, active_to) VALUES
('wb_drink', 'drink', 60, '08:00', '22:00'),
('wb_eat', 'eat', 240, '07:00', '21:00'),
('wb_rest', 'rest', 45, '08:00', '22:00'),
('wb_move', 'move', 90, '08:00', '22:00');

INSERT INTO settings (key, value) VALUES
('locale', '"en"'),
('global_mute', 'false'),
('master_volume', '0.8'),
('reminders_paused', 'false'),
('onboarding_done', 'false');

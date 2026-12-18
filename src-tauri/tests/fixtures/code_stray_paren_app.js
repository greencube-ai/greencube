import { Calendar } from './calendar.js';
import { TaskManager } from './taskManager.js';

class App {
    constructor() {
        this.calendar = new Calendar();
        this.taskManager = new TaskManager();
        this.init();
    }

    init() {
        this.setupEventListeners();
        this.renderCalendar();
    }

    setupEventListeners() {
        // Calendar navigation listeners
        document.getElementById('prevMonth').addEventListener('click', () => {
            this.calendar.changeMonth(-1);
        });
        document.getElementById('nextMonth').addEventListener('click', () => {
            this.calendar.changeMonth(1);
        });

        // Task addition listener (delegated to the main container)
        document.getElementById('addTaskButton').addEventListener('click', () => {
            const dateInput = document.getElementById('taskDateInput');
            const taskText = document.getElementById('taskDescriptionInput').value.trim();

            if (dateInput && taskText) {
                const dateString = dateInput.value;
                if (this.calendar.selectedDate.toISOString().split('T')[0] !== dateString) {
                    // If the user selects a different day, update the selected date and re-render
                    this.calendar.setSelectedDate(dateString);
                }
                
                if (taskText) {
                    this.taskManager.addTask(dateString, taskText);
                    document.getElementById('taskDescriptionInput').value = '';
                    dateInput.value = '';
                    this.renderTasks();
                }
            }
        });
    }

    renderCalendar() {
        this.calendar.render();
        this.renderTasks();
    }

    renderTasks() {
        const taskListContainer = document.getElementById('taskList');
        taskListContainer.innerHTML = '';

        const tasks = this.taskManager.getTasks();

        if (tasks.size === 0) {
            taskListContainer.innerHTML = '<p class="no-tasks">No tasks scheduled for this month.</p>';
            return;
        }

        // Sort tasks by date for better display (optional, but good practice)
        const sortedTaskEntries = Array.from(tasks.entries()).sort((a, b) => {
            // Assuming taskManager stores tasks keyed by date string, we need to parse them for sorting if needed.
            // For simplicity here, we rely on the Map iteration order or assume the taskManager provides a sorted list.
            // Since taskManager.getTasks() returns a Map, we iterate over it.
            return 0; 
        });


        sortedTaskEntries.forEach((([dateString, taskText]) => {
            const taskElement = document.createElement('div');
            taskElement.className = 'task-item';
            taskElement.dataset.date = dateString;

            taskElement.innerHTML = `
                <span class="task-date">${dateString}</span>
                <span class="task-text">${taskText}</span>
                <button class="delete-task-btn" data-date="${dateString}">Delete</button>
            `;

            taskListContainer.appendChild(taskElement);
        });

        // Attach delete listeners
        document.querySelectorAll('.delete-task-btn').forEach(button => {
            button.addEventListener('click', (e) => {
                const dateToDelete = e.target.dataset.date;
                this.taskManager.deleteTask(dateToDelete);
                this.renderTasks(); // Re-render the list
            });
        });
    }
}

document.addEventListener('DOMContentLoaded', () => {
    new App();
});